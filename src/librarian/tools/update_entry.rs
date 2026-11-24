use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::augmentation;
use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Args {
    id: String,
    entry_collection: String,
    entry_id: String,
    #[serde(default = "default_fields")]
    fields: Value,
}

fn default_fields() -> Value {
    json!({})
}

/// Argument parse for `update_entry`: pure, no catalog or filesystem access. `call` runs it
/// first, and [`preflight`] runs it alone so the worktree write guard can sit behind it.
fn parse_args(args: Value) -> Result<Args> {
    // `append_entry` names its payload `entry`; this action names its patch
    // `fields`. Nothing in the action name says which noun applies, so `entry` is
    // a natural guess — and an undeclared key is dropped before it reaches the
    // handler, which turned that guess into an empty patch and a success envelope.
    // Catch it by name so the error can say which parameter to use, instead of the
    // generic "nothing to patch" the catalog layer would give.
    // docs/issues/archive/2026-08-16-update-entry-ignores-an-unknown-patch-param-and-reports-success.md
    //
    // Refused whenever `entry` is present, not only when `fields` is absent. The
    // first version carried an `&& args.get("fields").is_none()` conjunct, which
    // narrowed the guard to the case that had been tested and let the both-present
    // call drop `entry` exactly as before — measured 2026-08-16:
    // `entry={"status":"done","task":"SENTINEL"}` + `fields={"status":"open"}`
    // returned `changed_fields: ["status"]` with the row's `task` untouched. Same
    // defect shape as the edit_file guard that covered one write path of three.
    if args.get("entry").is_some() {
        return Err(LibrarianRecoverableError::with_hint(
            "update_entry: `entry` is append_entry's parameter — this action takes `fields`"
                .to_string(),
            "Re-send the patch as fields={...}. `entry` is the whole row for a NEW entry; \
             `fields` is the subset to change on an existing one."
                .to_string(),
        ));
    }
    let a: Args = serde_json::from_value(args).map_err(|e| {
        super::deser_error(e, "update_entry", "doc(action=\"update_entry\") requires 'id', 'entry_collection' and 'entry_id'", "e.g. doc(action=\"update_entry\", id=\"<key>\", entry_collection=\"observations\", entry_id=\"T-17\", fields={\"status\": \"closed\"}). This patches ONE row; patch={params:...} would replace the whole collection.")
    })?;
    if !a.fields.is_object() {
        return Err(LibrarianRecoverableError::new(
            "update_entry: `fields` must be a JSON object",
        ));
    }
    Ok(a)
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// Patch one entry of a tracker's `entry_collection` in place.
///
/// The counterpart `append_entry` never had. Without it the only way to change a
/// row was `doc(update, patch={params:{…}})`, whose RFC 7396 array semantics
/// replace the whole collection — so flipping one row's status meant re-sending
/// every other row, and getting that wrong silently deleted them.
/// docs/issues/archive/2026-08-16-params-merge-patch-wipes-entry-arrays-with-no-guard.md
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let mut a = parse_args(args)?;
    // E6b (R16, R21, R26): with the write gate open, `id` is the text the caller typed (the door
    // left it) and the checkout's derived index names the tracker; a refusal there is the answer.
    // Only a tracker the index does not hold (a hex id only the old catalog holds) comes back here
    // for the old arm.
    if let Some(project) = super::derived_writes_open(ctx)? {
        if let super::write_target::WriteResolution::Derived(target) =
            super::write_target::resolve_for_write(ctx, project, "id", &a.id).await?
        {
            return call_derived(ctx, project, &target, a);
        }
    }
    // The old arm resolves its own `id` (R26): a hex id is only trimmed, so an id the door
    // resolved is unchanged, and a key that reached here unresolved (the gate closed since the
    // door, a direct caller) gets the old resolver's answer.
    a.id = super::doc_ref::resolve_one(
        ctx,
        "id",
        &a.id,
        crate::librarian::catalog::cite_text::KeyUse::Write,
    )?;
    let mut cat = ctx.catalog.lock();
    let _armed = super::arm_write_roots(ctx, &cat);
    let target = super::worktree::resolve_write_target(&mut cat, ctx, &a.id)?;
    let outcome = augmentation::update_entry(
        &mut cat,
        &target,
        &a.entry_collection,
        &a.entry_id,
        a.fields,
    )?;
    Ok(answer(outcome, &target))
}

/// The derived arm of `update_entry` (E6b-R16, R21) on `project`'s checkout, for the tracker
/// `target` the index holds. Params live in the old catalog, so a linked worktree is refused naming
/// the main checkout. In the main checkout the patch's own refusals run first, then
/// [`ensure_old_row`](super::old_row::ensure_old_row) gives the tracker its row (and a declared
/// sidecar's augmentation), an augmentation is required, and today's `augmentation::update_entry`
/// runs unchanged on that row, its snapshot write under the catalog lock (R21's named exception).
/// The answer and every refusal name the tracker by `rel_path` (and `key`), with `artifact_id` only
/// where the key cannot address it.
fn call_derived(
    ctx: &ToolContext,
    project: &crate::librarian::current_project::CurrentProject,
    target: &super::write_target::WriteTarget,
    a: Args,
) -> Result<Value> {
    use super::old_row::{
        ensure_old_row, refuse_catalog_only_in_worktree, refuse_without_augmentation, OldRowFacts,
    };
    if project.main_root.is_some() {
        return Err(refuse_catalog_only_in_worktree(
            "update_entry",
            &target.rel_path,
            "a params entry",
        ));
    }
    augmentation::refuse_entry_patch(&a.fields)?;
    let facts = OldRowFacts::read(ctx, &target.abs_path, &target.rel_path, "repo")?;
    let (id, outcome) = {
        let mut cat = ctx.catalog.lock();
        let ensured = ensure_old_row(&mut cat, ctx, &facts)?;
        if augmentation::get(&cat, &ensured.id)?.is_none() {
            return Err(refuse_without_augmentation(
                "update_entry",
                target,
                "an augmentation with an entry_collection",
            ));
        }
        let _armed = super::arm_write_roots(ctx, &cat);
        let outcome = augmentation::update_entry(
            &mut cat,
            &ensured.id,
            &a.entry_collection,
            &a.entry_id,
            a.fields,
        )
        .map_err(|e| target.rel_named(project, &ensured.id, e))?;
        (ensured.id, outcome)
    };
    let mut out = answer(outcome, &id);
    if let Some(obj) = out.as_object_mut() {
        obj.remove("artifact_id");
    }
    super::append_entry_derived::name_ledger(ctx, project, target, &id, &mut out);
    Ok(out)
}

/// The answer of a patch of the entry `outcome` names, on the row `target`.
fn answer(outcome: augmentation::UpdateEntryOutcome, target: &str) -> Value {
    let mut out = json!({
        "entry_id": outcome.entry_id,
        "artifact_id": target,
        "changed_fields": outcome.changed_fields,
        // Reported so a caller can assert cheaply that an entry update did not
        // change the row count — the failure mode this action exists to remove.
        "entries_total": outcome.entries_total,
    });
    // The catalog is machine-local and git-ignored, so a params change that
    // never reaches the body is a change no repo has. Advisory, and only for
    // trackers that demonstrably keep a body snapshot.
    if let Some(note) = outcome.snapshot_stale {
        out["snapshot_stale"] = json!(note);
    }
    // Reported only when true, and only because the two SILENCES are otherwise
    // identical to a caller: no `snapshot_stale` because the row was just re-rendered,
    // versus no `snapshot_stale` because this tracker keeps no snapshot. Those license
    // opposite next actions — nothing to do, versus update the table by hand — and the
    // response that omits both is the one a caller acts on.
    if outcome.row_resynced {
        out["row_resynced"] = json!(true);
    }
    // The THIRD silence, and it is here for the same argument as the second. A caller
    // seeing neither `snapshot_stale` nor `row_resynced` would otherwise be reading one
    // response for two facts that license opposite actions: the row was compared and is
    // current, versus nothing about this tracker's body was ever looked at. Reporting
    // only the written case and calling the rest silence is what let the note assert a
    // content claim it had not checked in the first place.
    if outcome.row_already_current {
        out["row_already_current"] = json!(true);
    }
    // The citation half, and independent of the row half above: `snapshot_stale` is
    // satisfied by an index row showing current values, while a row defines no token at
    // all. An entry can be perfectly in-sync and still be uncitable.
    if let Some(note) = outcome.undefined_in_body {
        out["undefined_in_body"] = json!(note);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::{artifact, augmentation, Catalog};
    use crate::librarian::tools::TestToolContextBuilder;

    fn mk_ctx() -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build()
    }

    fn seed(ctx: &ToolContext, id: &str) {
        let cat = ctx.catalog.lock();
        artifact::upsert(
            &cat,
            &artifact::TestArtifactRowBuilder::new(id)
                .with_abs_path(format!("/repo/docs/trackers/{id}.md"))
                .with_kind("tracker")
                .build(),
        )
        .unwrap();
        augmentation::upsert(
            &cat,
            &augmentation::AugmentationRow {
                artifact_id: id.to_string(),
                prompt: "p".into(),
                params: r#"{"tasks":[{"id":"T-1","status":"open"},{"id":"T-2","status":"open"}]}"#
                    .to_string(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-01-01T00:00:00.000Z".into(),
                updated_at: "2026-01-01T00:00:00.000Z".into(),
                render_template: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: Some("tasks".into()),
                refreshed_at_commit: None,
            },
        )
        .unwrap();
    }

    /// Seed a tracker whose file really exists. The default `seed` points at
    /// `/repo/docs/trackers/<id>.md`, which does not — fine for params-only
    /// assertions, useless for anything that reads the body.
    ///
    /// `rows` is explicit because the snapshot signal gates on the body carrying
    /// a MAJORITY of them; a fixture that leaves the ratio implicit lands on the
    /// wrong side of that gate without saying so.
    fn seed_with_body(
        ctx: &ToolContext,
        id: &str,
        path: &std::path::Path,
        body: &str,
        rows: &[&str],
    ) {
        std::fs::write(path, body).unwrap();
        let cat = ctx.catalog.lock();
        artifact::upsert(
            &cat,
            &artifact::TestArtifactRowBuilder::new(id)
                .with_abs_path(crate::util::fs::RepoPath::from(path).into_string())
                .with_kind("tracker")
                .build(),
        )
        .unwrap();
        let tasks: Vec<Value> = rows
            .iter()
            .map(|r| json!({"id": r, "status": "open"}))
            .collect();
        augmentation::upsert(
            &cat,
            &augmentation::AugmentationRow {
                artifact_id: id.to_string(),
                prompt: "p".into(),
                params: json!({ "tasks": tasks }).to_string(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-01-01T00:00:00.000Z".into(),
                updated_at: "2026-01-01T00:00:00.000Z".into(),
                // None on purpose — the signal must not depend on it.
                render_template: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: Some("tasks".into()),
                refreshed_at_commit: None,
            },
        )
        .unwrap();
    }

    /// docs/issues/archive/2026-08-16-append-entry-leaves-the-rendered-snapshot-stale-with-no-signal.md
    /// docs/issues/archive/2026-09-13-snapshot-stale-tests-row-presence-and-reports-a-content-claim.md
    ///
    /// The present-row branch: the id IS in the body, and the note must say so **without
    /// claiming the cells moved**, because on this path nothing compared them. The fixture
    /// declares no `snapshot_anchor`, so `resync_snapshot_row` returns `Undetermined` and the
    /// advisory is genuinely the only signal available — the majority case today.
    ///
    /// **Renamed 2026-09-14 from `..._says_the_committed_table_now_disagrees`, and the old name
    /// was the defect in miniature.** "The committed table now disagrees" is precisely the
    /// unverified assertion, and a test named after a claim will be restored to that claim by
    /// the next person reading the name for intent. The old body asserted
    /// `note.contains("PREVIOUS")` — pinning the rhetoric of a claim rather than its warrant.
    ///
    /// Asserts three things and deliberately not the sentence: that this is the present-row
    /// branch, that the message marks its own claim unverified, and that it names the action
    /// which would make it verifiable. The last is § *Testing Discipline*'s remedy-shape rule —
    /// a guard's predicate collects assertions and its remedy text collects none, so pin the
    /// SHAPE: cheap, survives rewording, reds exactly on the deletion that matters.
    #[tokio::test]
    async fn patching_a_rendered_row_without_an_anchor_flags_it_without_asserting_the_cells_moved()
    {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &path,
            "# Q\n\n| ID | status |\n| T-1 | open |\n| T-2 | open |\n| T-3 | open |\n",
            &["T-1", "T-2", "T-3", "T-4"],
        );

        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-1", "fields": {"status": "done"}}),
        )
        .await
        .unwrap();

        assert_eq!(result["changed_fields"], json!(["status"]));
        let note = result["snapshot_stale"]
            .as_str()
            .expect("a body that renders this row is still owed a signal when params move");

        assert!(
            note.contains("T-1") && !note.contains("not in it at all"),
            "must be the PRESENT-row branch, not the absent one — the two license different \
         actions, edit the row versus add it: {note}"
        );
        assert!(
            note.contains("UNVERIFIED"),
            "the note reads ids and never cells, so it must mark its claim unchecked rather \
         than assert the row is behind. Dropping this marker reintroduces \
         `01be550a9d05d5d1`, which fired on bodies that were provably current: {note}"
        );
        assert!(
            note.contains("snapshot_anchor"),
            "a message that admits it cannot answer must name what would — otherwise the \
         reader learns only that nobody looked, with no way to change that: {note}"
        );
    }

    /// Seeds a tracker that DOES render a snapshot: a `render_template`, plus a
    /// `snapshot_anchor` frontmatter key naming the table's header line.
    ///
    /// Separate from `seed_with_body`, which pins `render_template: None` on purpose
    /// ("the signal must not depend on it"). That test's claim and these are opposite
    /// halves — one asserts the advisory fires without a template, these assert the
    /// re-render happens with one — so they must not share a fixture.
    fn seed_rendered(
        ctx: &ToolContext,
        id: &str,
        path: &std::path::Path,
        body: &str,
        tmpl: &str,
        tasks: Value,
    ) {
        std::fs::write(path, body).unwrap();
        let cat = ctx.catalog.lock();
        artifact::upsert(
            &cat,
            &artifact::TestArtifactRowBuilder::new(id)
                .with_abs_path(crate::util::fs::RepoPath::from(path).into_string())
                .with_kind("tracker")
                .build(),
        )
        .unwrap();
        augmentation::upsert(
            &cat,
            &augmentation::AugmentationRow {
                artifact_id: id.to_string(),
                prompt: "p".into(),
                params: json!({ "tasks": tasks }).to_string(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-01-01T00:00:00.000Z".into(),
                updated_at: "2026-01-01T00:00:00.000Z".into(),
                render_template: Some(tmpl.to_string()),
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: Some("tasks".into()),
                refreshed_at_commit: None,
            },
        )
        .unwrap();
    }

    /// The point of the per-row re-render: patching `params` updates the committed
    /// table, so the two stop disagreeing without the caller editing the body by hand.
    ///
    /// **Asserts the OTHER rows are byte-identical**, which is the whole reason this is
    /// per-row rather than per-block. A block re-render would also produce a correct
    /// `T-1` here and would silently rewrite `T-2` from params — and on a real tracker
    /// the columns disagree about which side is current, so that is a loss dressed as a
    /// sync.
    #[tokio::test]
    async fn a_declared_anchor_re_renders_the_patched_row_and_leaves_the_others_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_rendered(
            &ctx,
            "fa0e000000000001",
            &path,
            // The T-2 row is deliberately NOT what the template would render for it
            // (`stale-on-purpose` vs `open`): if this were a block re-render it would be
            // overwritten, and that difference is what the assertion below detects.
            "---\nkind: tracker\nsnapshot_anchor: '| ID | status |'\n---\n\n# Q\n\n| ID | status |\n| T-1 | open |\n| T-2 | stale-on-purpose |\n\ntail\n",
            "| ID | status |\n{% for t in tasks %}| {{ t.id }} | {{ t.status }} |\n{% endfor %}",
            json!([{"id": "T-1", "status": "open"}, {"id": "T-2", "status": "open"}]),
        );

        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-1", "fields": {"status": "done"}}),
        )
        .await
        .unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("| T-1 | done |"),
            "the patched row must be re-rendered into the body: {text}"
        );
        assert!(
            text.contains("| T-2 | stale-on-purpose |"),
            "a per-ROW re-render must not touch any other row, even one params disagrees \
             with: {text}"
        );
        assert_eq!(
            result["row_resynced"], true,
            "the caller must be able to tell this silence from 'no snapshot here': {result}"
        );
        assert!(
            result.get("snapshot_stale").is_none(),
            "the row was just re-rendered, so the advisory must not ask for it again — the \
             `a1ca3baa` trap one field over: {result}"
        );
    }

    /// The `snapshot_stale_note` wiring, and it was **unguarded until this test existed**.
    ///
    /// Measured 2026-09-14 while mutation-testing `20159deb3f4d4c09`: reverting
    /// `snapshot_stale_note`'s call from `snapshot_rows_in_declared_block` back to the
    /// whole-document `body_snapshot_row_indices` left all 14 tests in this module green.
    /// The other two consumers were covered incidentally — the same revert at
    /// `append_entry` and `scan_snapshot_drift` reds six pre-existing tests — so the gap
    /// was in exactly one of three sites, which is § *Testing Discipline*'s "mutate once
    /// per guarded SITE, not once per feature" arriving as a real hole rather than a
    /// maxim.
    ///
    /// **Both readings produce a note, so a `is_some()` assertion would not discriminate.**
    /// The narrowed read cannot see `T-3` and says it is *absent from the table*; the wide
    /// read finds `T-3` in the unrelated table below and says its row *shows previous
    /// values* — advice that sends the reader to edit a row that is not there. Asserting
    /// on which of the two the system names is the discriminator, and it is already in the
    /// output rather than something this test has to compute.
    ///
    /// Fixture details that are load-bearing, both of them: `T-3`'s row sits under a
    /// DIFFERENT header (`| ref | note |`) behind a blank line, so the contiguity walk
    /// cannot legitimately reach it; and `params` claims three ids while the block renders
    /// two, because 2-of-3 is what clears `body_keeps_snapshot`'s majority — drop to one
    /// rendered row and the gate returns false, the advisory goes silent for an unrelated
    /// reason, and this test passes while testing nothing.
    #[tokio::test]
    async fn a_stray_row_in_another_table_cannot_mask_a_row_missing_from_the_declared_block() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_rendered(
            &ctx,
            "fa0e000000000001",
            &path,
            "---\nkind: tracker\nsnapshot_anchor: '| ID | status |'\n---\n\n# Q\n\n\
             | ID | status |\n| T-1 | open |\n| T-2 | open |\n\n\
             prose\n\n| ref | note |\n| T-3 | discussed in the 2026-08 review |\n",
            "| ID | status |\n{% for t in tasks %}| {{ t.id }} | {{ t.status }} |\n{% endfor %}",
            json!([{"id": "T-1", "status": "open"}, {"id": "T-2", "status": "open"},
                   {"id": "T-3", "status": "open"}]),
        );

        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-3", "fields": {"status": "done"}}),
        )
        .await
        .unwrap();

        let note = result["snapshot_stale"].as_str().unwrap_or_else(|| {
            panic!(
                "the block renders 2 of 3 claimed ids, so the majority \
                                       gate passes and an advisory is owed: {result}"
            )
        });
        assert!(
            note.contains("is not in it at all"),
            "T-3 has no row in the DECLARED block, so the advisory must say the row is \
             absent. Saying it 'still shows the PREVIOUS field values' means the stray \
             `| T-3 |` under `| ref | note |` was counted as a snapshot row, and sends the \
             reader to edit a row that does not exist: {note}"
        );
        assert!(
            !std::fs::read_to_string(&path)
                .unwrap()
                .contains("| T-3 | done |"),
            "and nothing may be written: with no row for T-3 inside the block, \
             `resync_snapshot_row` must decline rather than place one by guess"
        );
    }

    /// REPRODUCTION for `01be550a9d05d5d1`: the advisory asserts the body is behind when
    /// it is byte-identical to what the template renders.
    ///
    /// `snapshot_stale_note` branches on `in_body.contains(&num)` — PRESENCE — and then
    /// emits a sentence about CONTENT: *"still shows the PREVIOUS field values — params
    /// changed, the file did not."* It never receives the patched fields, so it could not
    /// compare them as written.
    ///
    /// **Patching a field the template does not render is the sharpest case**, because the
    /// rendered row cannot have changed: `owner` appears nowhere in the template, so the
    /// body is current by construction and no wording of "may be behind" is true either.
    /// It also shows the defect survives anchor adoption — `resync_snapshot_row` renders
    /// the row, finds `lines[idx] == new_row`, and returns `Ok(false)`, so the
    /// `row_resynced` suppression at the call site never fires and the note runs anyway.
    ///
    /// Measured live by a peer session the same day: three consecutive `update_entry`
    /// calls, each advising the body was behind while the body was current because they
    /// had copied the params value out of it. They read the advisory and disbelieved it,
    /// which is the cost — an advisory that cries wolf is worse than no advisory.
    #[tokio::test]
    async fn patching_an_unrendered_field_does_not_claim_the_body_is_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_rendered(
            &ctx,
            "fa0e000000000001",
            &path,
            "---\nkind: tracker\nsnapshot_anchor: '| ID | status |'\n---\n\n# Q\n\n\
             | ID | status |\n| T-1 | open |\n\ntail\n",
            // `owner` is deliberately absent from the template: the column set is the
            // whole point. Add it here and the patch below becomes a real change to the
            // rendered row, and this test stops discriminating.
            "| ID | status |\n{% for t in tasks %}| {{ t.id }} | {{ t.status }} |\n{% endfor %}",
            json!([{"id": "T-1", "status": "open", "owner": "a"}]),
        );

        let before = std::fs::read_to_string(&path).unwrap();
        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-1", "fields": {"owner": "b"}}),
        )
        .await
        .unwrap();

        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before,
            "precondition: the rendered row is unaffected by an `owner` patch, so the body \
             is current BY CONSTRUCTION — without this the assertion below would rest on a \
             claim about the template rather than an observation of the file"
        );
        assert!(
            result.get("snapshot_stale").is_none(),
            "the body renders exactly what params now say, so there is nothing to advise \
             about — and the message actually emitted asserts the opposite as fact: {result}"
        );
    }

    /// The negative control, and the majority case: an artifact that declares no
    /// `snapshot_anchor` behaves exactly as before — body untouched, advisory fires.
    ///
    /// Without this, making the re-render unconditional would pass the test above.
    #[tokio::test]
    async fn without_a_declared_anchor_the_body_is_untouched_and_the_advisory_still_fires() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        let before = "---\nkind: tracker\n---\n\n# Q\n\n| ID | status |\n| T-1 | open |\n\ntail\n";
        seed_rendered(
            &ctx,
            "fa0e000000000001",
            &path,
            before,
            "| ID | status |\n{% for t in tasks %}| {{ t.id }} | {{ t.status }} |\n{% endfor %}",
            json!([{"id": "T-1", "status": "open"}]),
        );

        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-1", "fields": {"status": "done"}}),
        )
        .await
        .unwrap();

        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before,
            "an artifact that did not opt in must not have its body written at all"
        );
        assert!(
            result.get("row_resynced").is_none(),
            "row_resynced is reported only when true: {result}"
        );
        assert!(
            result["snapshot_stale"].is_string(),
            "the advisory is the fallback for exactly this case: {result}"
        );
    }

    /// The empty-cell guard, and the rollback that makes it safe.
    ///
    /// MiniJinja renders an UNDEFINED variable as the empty string, pinned as intended
    /// by `missing_var_does_not_error_by_default`. Correct for a context bundle, where
    /// a blank cell is cosmetic; against a file it turns a removed or renamed `params`
    /// key into silent truncation of real content.
    ///
    /// **Asserts the params change was ROLLED BACK**, not merely that the call errored.
    /// The write runs inside the caller's transaction precisely so a refused splice
    /// cannot leave params ahead of the body — a half-applied pair is worse than a
    /// refused one, and only reading params back can tell the two apart.
    #[tokio::test]
    async fn a_render_that_would_blank_a_cell_is_refused_and_the_params_change_rolls_back() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        let before = "---\nkind: tracker\nsnapshot_anchor: '| ID | status | note |'\n---\n\n# Q\n\n| ID | status | note |\n| T-1 | open | keep-me |\n\ntail\n";
        seed_rendered(
            &ctx,
            "fa0e000000000001",
            &path,
            before,
            "| ID | status | note |\n{% for t in tasks %}| {{ t.id }} | {{ t.status }} | {{ t.note }} |\n{% endfor %}",
            json!([{"id": "T-1", "status": "open", "note": "keep-me"}]),
        );

        // Deleting `note` makes the template render its cell empty rather than fail.
        let err = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-1", "fields": {"note": null}}),
        )
        .await
        .unwrap_err();
        let msg = format!("{err}");
        assert!(
            msg.contains("fewer populated cells"),
            "the refusal must name WHY, or the caller cannot tell it from a write error: {msg}"
        );

        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before,
            "the body must be byte-identical after a refused splice"
        );
        let cat = ctx.catalog.lock();
        let aug = augmentation::get(&cat, "fa0e000000000001")
            .unwrap()
            .unwrap();
        let params: Value = serde_json::from_str(&aug.params).unwrap();
        assert_eq!(
            params["tasks"][0]["note"], "keep-me",
            "the params write must have ROLLED BACK — a refused splice that left params \
             ahead would create the very disagreement this feature removes: {params}"
        );
    }

    /// The other branch: the row is not rendered at all, so it exists only in
    /// the git-ignored catalog.
    #[tokio::test]
    async fn patching_an_unrendered_row_says_it_is_absent_from_the_body_entirely() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &path,
            "# Q\n\n| ID | status |\n| T-1 | open |\n| T-2 | open |\n| T-3 | open |\n",
            &["T-1", "T-2", "T-3", "T-4"],
        );

        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-4", "fields": {"status": "done"}}),
        )
        .await
        .unwrap();

        let note = result["snapshot_stale"].as_str().unwrap();
        assert!(
            note.contains("not in it at all"),
            "T-4 is absent, not merely stale — the two need different remedies: {note}"
        );
    }

    /// The gate again: a prose-only tracker keeps its rows in params by design.
    #[tokio::test]
    async fn patching_a_prose_only_tracker_says_nothing_about_snapshots() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prose.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &path,
            "# Notes\n\nprose only.\n",
            &["T-1", "T-2"],
        );

        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-1", "fields": {"status": "done"}}),
        )
        .await
        .unwrap();

        assert!(
            result.get("snapshot_stale").is_none(),
            "no body snapshot means nothing can be behind, got: {result}"
        );
    }
    /// docs/issues/2026-09-24-residual-append-entry-keeps-rendered-snapshot-in-sync.md
    ///
    /// The advisory is for ledgers that KEEP a rendered table. A ledger whose entries are
    /// `## T-N — title` sections keeps none (the `tool-usage-patterns` shape: defining
    /// headings, 0 table rows), so `snapshot_stale` has no table to be about and its remedy
    /// ("update the row in the table") names something that does not exist.
    ///
    /// **The control is the second half and is what makes the first evidence.** Same ids,
    /// same params, same patch; the only change is that the ids are rows of a table instead
    /// of headings. `snapshot_stale` is `None` for a ledger with no table AND for a broken
    /// check, so the absence assertion alone is monotone under removal and would stay green
    /// with the whole advisory deleted.
    #[tokio::test]
    async fn patching_a_headings_only_ledger_says_no_snapshot_exists_to_be_behind() {
        let patch = json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                           "entry_id": "T-1", "fields": {"status": "done"}});

        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &tmp.path().join("log.md"),
            "# L\n\n## T-1 — first\n\nbody\n\n## T-2 — second\n\nbody\n\n## T-3 — third\n\nbody\n",
            &["T-1", "T-2", "T-3"],
        );
        let result = call(&ctx, patch.clone()).await.unwrap();
        assert_eq!(result["changed_fields"], json!(["status"]));
        assert!(
            result.get("snapshot_stale").is_none(),
            "no table rows means no rendered snapshot, so nothing can be stale: {result}"
        );

        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &tmp.path().join("log.md"),
            "# L\n\n| ID | status |\n|---|---|\n| T-1 | open |\n| T-2 | open |\n| T-3 | open |\n",
            &["T-1", "T-2", "T-3"],
        );
        let control = call(&ctx, patch).await.unwrap();
        assert!(
            control["snapshot_stale"].is_string(),
            "CONTROL: the same ids as table rows ARE a snapshot and must still be flagged: {control}"
        );
    }

    /// The `system-retrospective-improvements` shape: 5 defining headings and two ids
    /// (`T-1`, `T-2`) cited as the first cell of an unrelated table. The advisory is keyed on
    /// the table covering a MAJORITY of the ledger's ids; a minority is a citation.
    ///
    /// Control inside the test for the reason the sibling gives: a loosened gate and a
    /// fixture the check never reaches are indistinguishable by silence alone. The control
    /// covers 3 of the 5 ids, one over the majority line, so it fails if the gate is pushed
    /// UP past a real snapshot as well as if it is dropped.
    #[tokio::test]
    async fn patching_a_heading_ledger_that_cites_two_ids_in_a_table_stays_silent() {
        let headings = "## T-1 — one\n\nb\n\n## T-2 — two\n\nb\n\n## T-3 — three\n\nb\n\n\
                        ## T-4 — four\n\nb\n\n## T-5 — five\n\nb\n\n";
        let rows = &["T-1", "T-2", "T-3", "T-4", "T-5"];
        let patch = json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                           "entry_id": "T-4", "fields": {"status": "done"}});

        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &tmp.path().join("log.md"),
            // Load-bearing: the ids are the FIRST cell of each row. In any later cell they
            // would not be counted at all and this would be a heading-only body again.
            &format!("# L\n\n{headings}| Finding | Cause |\n|---|---|\n| T-1 | x |\n| T-2 | y |\n"),
            rows,
        );
        let result = call(&ctx, patch.clone()).await.unwrap();
        assert!(
            result.get("snapshot_stale").is_none(),
            "2 of 5 ids cited in a table is a citation, not a snapshot: {result}"
        );

        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &tmp.path().join("log.md"),
            &format!(
                "# L\n\n{headings}| ID | status |\n|---|---|\n| T-1 | x |\n| T-2 | y |\n| T-3 | z |\n"
            ),
            rows,
        );
        let control = call(&ctx, patch).await.unwrap();
        assert!(
            control["snapshot_stale"]
                .as_str()
                .is_some_and(|n| n.contains("not in it at all")),
            "CONTROL: 3 of 5 ids as rows is a snapshot, and T-4 is absent from it: {control}"
        );
    }

    /// docs/issues/archive/2026-08-18-an-index-row-satisfies-the-drift-check-but-defines-no-citable-token.md
    ///
    /// The bug, end to end. This body is the same row-only shape
    /// `patching_a_rendered_row_says_the_committed_table_now_disagrees` uses, and
    /// that is the point: the row question was always answered here while the
    /// citation question went unasked. Asserting BOTH fields on one response is
    /// what pins them as orthogonal — an entry can be perfectly in-sync with its
    /// rendered row and still be uncitable.
    #[tokio::test]
    async fn patching_a_row_only_ledger_also_reports_that_nothing_can_cite_it() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &path,
            "# Q\n\n| ID | status |\n| T-1 | open |\n| T-2 | open |\n| T-3 | open |\n",
            &["T-1", "T-2", "T-3"],
        );

        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-1", "fields": {"status": "done"}}),
        )
        .await
        .unwrap();

        let note = result["undefined_in_body"]
            .as_str()
            .expect("a ledger with no heading anywhere must say so");
        assert!(
            note.contains("defines NO"),
            "no T-N is defined anywhere, so this is a whole-ledger format issue and \
                 must not read as one row's omission: {note}"
        );
        assert!(
            note.contains("T-N"),
            "the message has to name the prefix, since the remedy is per-ledger: {note}"
        );
        assert!(
            result["snapshot_stale"].is_string(),
            "the row half still fires independently — the two are orthogonal, which \
                 is the whole reason a second field was needed: {result}"
        );
    }

    /// The negative control. Without it, a mutation that made
    /// `undefined_in_body` unconditional would pass every other test here.
    #[tokio::test]
    async fn patching_an_entry_that_has_its_own_heading_reports_no_citation_gap() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("log.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &path,
            "# L\n\n## T-1 — first\n\nbody\n\n## T-2 — second\n\nbody\n",
            &["T-1", "T-2"],
        );

        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-1", "fields": {"status": "done"}}),
        )
        .await
        .unwrap();

        assert!(
            result.get("undefined_in_body").is_none(),
            "`## T-1 — first` defines the token, so there is no citation gap: {result}"
        );
    }

    /// The third case, and the one that justifies three outcomes instead of a bool:
    /// this ledger demonstrably writes definitions and T-2 missed one. The remedy is
    /// one heading, so the message must blame the entry — telling this author it is a
    /// whole-ledger format issue would send them to migrate a format that is fine.
    #[tokio::test]
    async fn patching_an_undefined_entry_in_a_defining_ledger_blames_the_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("log.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "fa0e000000000001",
            &path,
            "# L\n\n## T-1 — first\n\nbody\n\n| ID | status |\n| T-2 | open |\n",
            &["T-1", "T-2"],
        );

        let result = call(
            &ctx,
            json!({"id": "fa0e000000000001", "entry_collection": "tasks",
                   "entry_id": "T-2", "fields": {"status": "done"}}),
        )
        .await
        .unwrap();

        let note = result["undefined_in_body"]
            .as_str()
            .expect("T-2 has no heading");
        assert!(
            note.contains("has no `## T-2 — <title>` heading"),
            "must name the exact heading to write: {note}"
        );
        assert!(
            note.contains("defines its other entries"),
            "and must distinguish itself from the whole-ledger case: {note}"
        );
    }

    #[tokio::test]
    async fn call_patches_one_row_and_reports_what_changed() {
        let ctx = mk_ctx();
        seed(&ctx, "fa0e000000000001");

        let out = call(
            &ctx,
            json!({
                "action": "update_entry",
                "id": "fa0e000000000001",
                "entry_collection": "tasks",
                "entry_id": "T-2",
                "fields": {"status": "done"}
            }),
        )
        .await
        .unwrap();

        assert_eq!(out["entry_id"], "T-2");
        assert_eq!(out["changed_fields"], json!(["status"]));
        assert_eq!(out["entries_total"], 2);

        let cat = ctx.catalog.lock();
        let row = augmentation::get(&cat, "fa0e000000000001")
            .unwrap()
            .unwrap();
        let params: Value = serde_json::from_str(&row.params).unwrap();
        assert_eq!(params["tasks"][0]["status"], "open");
        assert_eq!(params["tasks"][1]["status"], "done");
    }

    #[tokio::test]
    async fn call_rejects_non_object_fields() {
        let ctx = mk_ctx();
        seed(&ctx, "fa0e000000000001");

        let err = call(
            &ctx,
            json!({
                "id": "fa0e000000000001",
                "entry_collection": "tasks",
                "entry_id": "T-1",
                "fields": ["status"]
            }),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("fields"), "got: {err}");
    }

    /// `append_entry` names its payload `entry`; this action names its patch
    /// `fields`. Nothing in the action name says which noun applies, so `entry` is
    /// a natural guess — and an undeclared key is dropped before it reaches the
    /// handler, so the guess used to become an empty patch and a success envelope
    /// with `changed_fields: []`.
    ///
    /// Reported from a real session: ~1.4 KB of text sent as `entry=`, exit
    /// success, row unchanged.
    /// docs/issues/archive/2026-08-16-update-entry-ignores-an-unknown-patch-param-and-reports-success.md
    ///
    /// **Both rows matter.** The first guard shipped as
    /// `entry.is_some() && fields.is_none()`, which left the both-present case
    /// dropping `entry` exactly as before — measured 2026-08-16:
    /// `entry={"status":"done","task":"SENTINEL"}` + `fields={"status":"open"}`
    /// returned `changed_fields: ["status"]` with the row's `task` untouched. A
    /// conjunct that narrows a guard to the case you happened to test is the same
    /// defect shape as the edit_file guard that covered one write path of three.
    #[tokio::test]
    async fn call_rejects_the_entry_param_and_names_fields() {
        for (label, extra) in [
            ("entry alone", json!({"entry": {"status": "done"}})),
            (
                "entry alongside fields",
                json!({"entry": {"status": "done"}, "fields": {"status": "open"}}),
            ),
        ] {
            let ctx = mk_ctx();
            seed(&ctx, "fa0e000000000001");

            let mut args = json!({
                "action": "update_entry",
                "id": "fa0e000000000001",
                "entry_collection": "tasks",
                "entry_id": "T-1",
            });
            for (k, v) in extra.as_object().unwrap() {
                args[k] = v.clone();
            }

            let err = call(&ctx, args)
                .await
                .expect_err(&format!("{label}: `entry` must be refused"));

            let msg = format!("{err:?}");
            assert!(
                msg.contains("fields"),
                "{label}: the error must name the parameter that IS accepted: {msg}"
            );

            // And it must not have written anything on the way to that error.
            let cat = ctx.catalog.lock();
            let row = augmentation::get(&cat, "fa0e000000000001")
                .unwrap()
                .unwrap();
            let params: Value = serde_json::from_str(&row.params).unwrap();
            assert_eq!(params["tasks"][0]["status"], "open", "{label}");
        }
    }

    #[tokio::test]
    async fn call_rejects_an_empty_fields_patch() {
        let ctx = mk_ctx();
        seed(&ctx, "fa0e000000000001");

        let err = call(
            &ctx,
            json!({
                "id": "fa0e000000000001",
                "entry_collection": "tasks",
                "entry_id": "T-1",
                "fields": {}
            }),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("empty"), "got: {err}");
    }

    #[tokio::test]
    async fn call_surfaces_the_known_ids_when_the_entry_id_is_wrong() {
        let ctx = mk_ctx();
        seed(&ctx, "fa0e000000000001");

        let err = call(
            &ctx,
            json!({
                "id": "fa0e000000000001",
                "entry_collection": "tasks",
                "entry_id": "T-7",
                "fields": {"status": "done"}
            }),
        )
        .await
        .unwrap_err();
        let msg = format!("{err:?}");
        assert!(msg.contains("T-7"), "must name the missing id: {msg}");
        assert!(
            msg.contains("T-1") && msg.contains("T-2"),
            "must list the ids that do exist, or the caller re-reads the whole \
             collection to find its typo: {msg}"
        );
    }

    /// The derived arm of `update_entry` (E6b Task 11: R16, R21, R26): the tracker resolved over
    /// the checkout's derived index, its row made by `ensure_old_row`, then today's catalog
    /// function on that row. Refused from a linked worktree; no refusal names an absolute path, a
    /// 16-hex id in place of `rel_path`, or `reindex`.
    mod derived {
        use super::super::call;
        use crate::librarian::catalog::artifact;
        use crate::librarian::catalog::augmentation::{self, AugmentationRow};
        use crate::librarian::derived::testkit::{linked_worktree, opted_in};
        use crate::librarian::tools::artifact::Artifact;
        use crate::librarian::tools::testfixture::{
            assert_names_no_path, break_derived_index, catalog_snapshot, derived_ctx, id_at,
            indexed_row, old_arm_legs, plain, BROKEN_INDEX_REFUSAL,
        };
        use crate::librarian::tools::{Tool, ToolContext};
        use serde_json::{json, Value};
        use std::path::{Path, PathBuf};

        const QUEUE: &str = "docs/trackers/queue.md";
        const QUEUE_TEXT: &str = "---\nkind: tracker\ntitle: Queue\nstatus: active\nsnapshot_anchor: '| ID | status |'\n---\n\n# Queue\n\n| ID | status |\n| T-1 | open |\n| T-2 | open |\n\n## T-1 — First\n\n## T-2 — Second\n";
        const TEMPLATE: &str =
            "| ID | status |\n{% for t in tasks %}| {{ t.id }} | {{ t.status }} |\n{% endfor %}";
        const TASKS: &str = "docs/trackers/tasks.md";
        const SIDECAR: &str = "docs/augmentations/tasks.yaml";

        /// The tracker `tasks`, declaring the sidecar when `declared`.
        fn tasks_text(declared: bool) -> String {
            let declaration = if declared {
                format!("expects_augmentation: {SIDECAR}\n")
            } else {
                String::new()
            };
            format!(
                "---\nkind: tracker\ntitle: Tasks\nstatus: active\nentry_prefix: T\n{declaration}---\n\n# Tasks\n\n## Archive\n"
            )
        }

        /// The augmentation of the row `id`: the collection `tasks` holding T-1 and T-2.
        fn aug(id: &str, render_template: Option<&str>) -> AugmentationRow {
            AugmentationRow {
                artifact_id: id.into(),
                prompt: "p".into(),
                params: json!({"tasks": [{"id": "T-1", "status": "open"},
                                         {"id": "T-2", "status": "open"}]})
                .to_string(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-01-01T00:00:00.000Z".into(),
                updated_at: "2026-01-01T00:00:00.000Z".into(),
                render_template: render_template.map(str::to_string),
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: Some("tasks".into()),
                refreshed_at_commit: None,
            }
        }

        async fn update_entry(ctx: &ToolContext, args: Value) -> anyhow::Result<Value> {
            let mut args = args;
            args["action"] = json!("update_entry");
            Artifact.call(ctx, args).await
        }

        fn patch(id: &str, collection: &str, entry: &str) -> Value {
            json!({"id": id, "entry_collection": collection, "entry_id": entry,
                   "fields": {"status": "done"}})
        }

        fn refusal(result: anyhow::Result<Value>) -> String {
            format!(
                "{:#}",
                result.expect_err("the update_entry must be refused")
            )
        }

        fn read(path: &Path) -> String {
            std::fs::read_to_string(path).unwrap()
        }

        fn params_of(ctx: &ToolContext, id: &str) -> Value {
            serde_json::from_str(
                &augmentation::get(&ctx.catalog.lock(), id)
                    .unwrap()
                    .unwrap()
                    .params,
            )
            .unwrap()
        }

        /// An opted-in checkout holding the queue, its row and augmentation (with the template
        /// that renders its snapshot) in the old catalog; the session's context.
        fn queue_checkout() -> (tempfile::TempDir, PathBuf, ToolContext, String) {
            let (tmp, root) = opted_in(&[(QUEUE, QUEUE_TEXT)]);
            let ctx = derived_ctx(plain(&root), &[indexed_row(&root, QUEUE)]);
            let id = id_at(&root, QUEUE);
            augmentation::upsert(&ctx.catalog.lock(), &aug(&id, Some(TEMPLATE))).unwrap();
            (tmp, root, ctx, id)
        }

        /// R16, R21: in the main checkout the patch runs today's `augmentation::update_entry` on
        /// the row at the tracker's path: the params row changes and the snapshot row in the body
        /// is re-rendered. The answer names the tracker by key and `rel_path`, without
        /// `artifact_id` (the key addresses it).
        #[tokio::test]
        async fn update_entry_on_the_main_checkout_patches_the_row_and_resyncs_the_snapshot() {
            let (_tmp, root, ctx, id) = queue_checkout();

            let out = update_entry(&ctx, patch("queue", "tasks", "T-1"))
                .await
                .unwrap();

            assert_eq!(
                out,
                json!({"entry_id": "T-1", "changed_fields": ["status"], "entries_total": 2,
                       "row_resynced": true, "key": "queue", "rel_path": QUEUE}),
                "{out}"
            );
            assert_eq!(params_of(&ctx, &id)["tasks"][0]["status"], json!("done"));
            let text = read(&root.join(QUEUE));
            assert!(
                text.contains("| T-1 | done |\n| T-2 | open |"),
                "the patched row is re-rendered, the other left: {text}"
            );
        }

        /// R21: a declared tracker with no row gets its row and its augmentation from the committed
        /// sidecar through `ensure_old_row`: the patch then reaches today's catalog function (the
        /// sidecar's params are empty, so the first patch finds no entry array, named by
        /// `rel_path`); after an append the patch lands.
        #[tokio::test]
        async fn update_entry_on_a_declared_tracker_with_no_row_gets_its_augmentation_from_ensure_old_row(
        ) {
            let (_tmp, root) = opted_in(&[
                (TASKS, &tasks_text(true)),
                (SIDECAR, "prompt: Track tasks.\nentry_collection: items\n"),
            ]);
            let ctx = derived_ctx(plain(&root), &[]);
            let id = id_at(&root, TASKS);

            let msg = refusal(update_entry(&ctx, patch("tasks", "items", "T-1")).await);

            assert_eq!(
                msg,
                format!("update_entry: `items` holds no entry array on artifact `{TASKS}`"),
                "the augmentation came from the sidecar, so the patch reached the collection"
            );
            assert!(artifact::get(&ctx.catalog.lock(), &id).unwrap().is_some());
            assert_eq!(
                augmentation::get(&ctx.catalog.lock(), &id)
                    .unwrap()
                    .expect("attached from the committed sidecar")
                    .prompt,
                "Track tasks."
            );

            Artifact
                .call(
                    &ctx,
                    json!({"action": "append_entry", "id": "tasks", "id_prefix": "T",
                           "entry_collection": "items", "entry": {"status": "open"},
                           "title": "First", "body": "b", "anchor_heading": "## Archive"}),
                )
                .await
                .unwrap();
            let out = update_entry(&ctx, patch("tasks", "items", "T-1"))
                .await
                .unwrap();
            assert_eq!(out["changed_fields"], json!(["status"]), "{out}");
            assert_eq!(params_of(&ctx, &id)["items"][0]["status"], json!("done"));
        }

        /// R16, R21: params live in the old catalog and are applied only from the main checkout: a
        /// patch from a linked worktree is refused naming it, before anything is written.
        #[tokio::test]
        async fn update_entry_in_a_worktree_refuses_naming_the_main_checkout() {
            let (_tmp, main, wt, project) = linked_worktree(&[(QUEUE, QUEUE_TEXT)]);
            let main_row = indexed_row(&main, QUEUE);
            let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
            augmentation::upsert(&ctx.catalog.lock(), &aug(&main_row.id, Some(TEMPLATE))).unwrap();
            let snapshot = catalog_snapshot(&ctx, &main);

            let err = update_entry(&ctx, patch("queue", "tasks", "T-1"))
                .await
                .unwrap_err();

            let refusal = err
                .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .expect("recoverable");
            assert_eq!(
                refusal.message,
                format!(
                    "doc(action=\"update_entry\") on `{QUEUE}` from a linked worktree cannot \
                     apply a params entry: it is kept in the old catalog and applied only from \
                     the main checkout"
                )
            );
            assert_eq!(
                refusal.hint.as_deref(),
                Some("Run it in the main checkout. Nothing has been written.")
            );
            assert_eq!(catalog_snapshot(&ctx, &main), snapshot);
            for root in [&main, &wt] {
                assert_eq!(read(&root.join(QUEUE)), QUEUE_TEXT);
            }
        }

        /// E4a-R10: no refusal of the derived arm names an absolute path or `reindex`, and none
        /// names the row's 16-hex id where `rel_path` names the tracker (unlike the old catalog's
        /// own texts, `augmentation.rs`'s "artifact `<id>` has no augmentation").
        #[tokio::test]
        async fn refusals_name_no_absolute_path() {
            let (tmp, root, ctx, id) = queue_checkout();
            for (rel, text) in [
                (TASKS, tasks_text(true)),
                ("docs/trackers/bare.md", tasks_text(false)),
                ("docs/x/dup.md", "# X\n".to_string()),
                ("docs/y/dup.md", "# Y\n".to_string()),
            ] {
                std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
                std::fs::write(root.join(rel), text).unwrap();
            }
            std::fs::create_dir_all(root.join(SIDECAR).parent().unwrap()).unwrap();
            std::fs::write(root.join(SIDECAR), "prompt: p\nentry_collection: items\n").unwrap();
            let mut texts = Vec::new();
            for args in [
                patch("nothing-has-this-key", "tasks", "T-1"),
                patch("dup", "tasks", "T-1"),
                patch("bare", "tasks", "T-1"),
                patch("tasks", "items", "T-1"),
                patch("queue", "tasks", "T-9"),
                patch("queue", "other", "T-1"),
                json!({"id": "queue", "entry_collection": "tasks", "entry_id": "T-1",
                       "fields": {}}),
            ] {
                texts.push(refusal(update_entry(&ctx, args).await));
            }
            let bare = id_at(&root, "docs/trackers/bare.md");
            let tasks = id_at(&root, TASKS);
            // A worktree.
            let (wt_tmp, main, wt, project) = linked_worktree(&[(QUEUE, QUEUE_TEXT)]);
            let wctx = derived_ctx(project, &[indexed_row(&main, QUEUE)]);
            texts.push(refusal(
                update_entry(&wctx, patch("queue", "tasks", "T-1")).await,
            ));
            // A broken index.
            break_derived_index(&root);
            let broken = refusal(update_entry(&ctx, patch("queue", "tasks", "T-1")).await);
            assert!(broken.contains(BROKEN_INDEX_REFUSAL), "{broken}");
            texts.push(broken);

            assert_eq!(texts.len(), 9, "{texts:#?}");
            assert_names_no_path(&texts, &[tmp.path(), &root, wt_tmp.path(), &main, &wt]);
            for msg in &texts {
                for hex in [&id, &bare, &tasks] {
                    assert!(!msg.contains(hex.as_str()), "names a 16-hex id: {msg}");
                }
            }
        }

        /// A checkout that has not opted in, and an opted-in one with the rollback switch set,
        /// patch as the old arm did: the two legs write alike (compared by `catalog_snapshot` and
        /// the file), each answering as the old arm answers there. A linked worktree with the
        /// switch set forks the main row and its augmentation as the old arm does.
        #[tokio::test]
        async fn update_entry_writes_exactly_as_before() {
            let [not_opted, switch, worktree] = old_arm_legs(&[(QUEUE, QUEUE_TEXT)]);
            let fwd = |path: PathBuf| crate::util::fs::to_forward_slash(&path);

            let mut written = Vec::new();
            for leg in [&not_opted, &switch, &worktree] {
                let id = id_at(&leg.root, QUEUE);
                augmentation::upsert(&leg.ctx.catalog.lock(), &aug(&id, Some(TEMPLATE))).unwrap();
            }
            for leg in [&not_opted, &switch] {
                let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
                let out = update_entry(ctx, patch("queue", "tasks", "T-1"))
                    .await
                    .unwrap_or_else(|e| panic!("{label}: {e:#}"));
                let want = if std::ptr::eq(leg, &not_opted) {
                    json!({"entry_id": "T-1", "artifact_id": id_at(root, QUEUE),
                           "changed_fields": ["status"], "entries_total": 2,
                           "row_resynced": true,
                           "abs_path": fwd(root.join(QUEUE)), "rel_path": QUEUE})
                } else {
                    json!({"entry_id": "T-1", "changed_fields": ["status"], "entries_total": 2,
                           "row_resynced": true, "key": "queue", "rel_path": QUEUE})
                };
                assert_eq!(out, want, "{label}");
                written.push((read(&root.join(QUEUE)), catalog_snapshot(ctx, root)));
            }
            assert!(written[0].0.contains("| T-1 | done |"), "{}", written[0].0);
            assert_eq!(written[0], written[1], "the two legs write alike");

            let wt_root = worktree
                .ctx
                .current_project
                .as_ref()
                .unwrap()
                .git_root
                .clone();
            update_entry(&worktree.ctx, patch("queue", "tasks", "T-1"))
                .await
                .unwrap();
            assert_eq!(
                params_of(&worktree.ctx, &id_at(&wt_root, QUEUE))["tasks"][0]["status"],
                json!("done"),
                "the old arm forks the main row in a worktree"
            );
            assert_eq!(
                params_of(&worktree.ctx, &id_at(&worktree.root, QUEUE))["tasks"][0]["status"],
                json!("open"),
                "the main row's params are merge_worktree's to move"
            );
        }

        /// R26 (T10-C1): the old arm resolves its `id` on entry, so a key that reaches it
        /// unresolved (the gate closed between the door and the verb, or a direct caller of
        /// `update_entry::call`) resolves to the row's id, never used as given.
        #[tokio::test]
        async fn update_entry_resolves_a_key_that_reaches_its_old_arm_unresolved() {
            let [not_opted, switch, _worktree] = old_arm_legs(&[(QUEUE, QUEUE_TEXT)]);
            for leg in [&not_opted, &switch] {
                let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
                let id = id_at(root, QUEUE);
                augmentation::upsert(&ctx.catalog.lock(), &aug(&id, None)).unwrap();
                let out = call(ctx, patch("[[queue]]", "tasks", "T-2"))
                    .await
                    .unwrap_or_else(|e| panic!("{label}: {e:#}"));
                assert_eq!(out["artifact_id"], json!(id), "{label}: {out}");
                assert_eq!(params_of(ctx, &id)["tasks"][1]["status"], json!("done"));
            }
        }
    }
}
