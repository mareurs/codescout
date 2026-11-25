//! The derived arm of `doc(action="link")` (E6b Task 11: R12, R17, R19, R26, I-1, I-8).
//!
//! With the write gate open, `src_id` and `dst_id` reach the verb as typed (R26) and are resolved
//! over the checkout's derived index in one read ([`resolve_many`]). A source the index does not
//! hold (a hex id only the old catalog holds) takes the old arm unchanged, and so does a superseding
//! link whose destination the index does not hold (the old arm writes that destination's file); a
//! plain link to such a destination keeps its hex id on the edge.
//!
//! The order is R17's:
//!
//! 1. every refusal that needs no row: a plain link to an id no row holds; a link with no text
//!    home (E7b-1 R5: a source that is a shared document (a ledger, a collection index, frontmatter
//!    that does not parse), a rel that gives no label, a destination with no `[[key]]` form: a
//!    link to a ledger is allowed); a superseding link to a lifecycle entry (judged by its path, so
//!    a rowless entry is refused too, I-8); then the source half of the relation line planned
//!    read-only, so a source that cannot take the line refuses before the destination is written;
//! 2. the files, with no catalog lock held: a superseding link's destination `status: superseded`
//!    ([`write_field_to_file`]), then the relation line in the source, `[[key]]` of the destination
//!    ([`target_form`]);
//! 3. the rows: each end the index holds through [`ensure_old_row`] (in a linked worktree, the fork
//!    of a document the main checkout has a row for, I-1), which brings the row in step with the
//!    file just written (the destination's status included: never `artifact::upsert`), then one
//!    short transaction for the edge, then the best-effort `superseded_by` event of the old arm. A
//!    failure puts the source back and, for a superseding link, says the destination already
//!    changed (its status write is idempotent, as on the old arm); the ensured rows stay (they name
//!    files that exist).
//!
//! The answer has the old arm's shape, naming each document by `key` and `rel_path`, with `id`
//! only where the key cannot address it. No refusal names an absolute path or `reindex`.

use anyhow::Result;
use serde_json::{json, Value};

use super::event_create_derived::{old_hex, target_form, undone};
use super::link::{
    link_row, lower_error, note_destination_change, refuse_shared_source, refuse_unwritable_link,
    splice_line, superseded_by_event, superseding_an_entry, Args, Twin, REL_INSTEAD,
    TARGET_INSTEAD, TWIN_WHAT,
};
use super::old_row::{ensure_old_row, OldRowFacts};
use super::update::write_field_to_file;
use super::write_target::{name_answer, resolve_many, WriteResolution, WriteTarget};
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::link_text::{is_superseding, label_for_rel};
use crate::librarian::catalog::{artifact, events, links};
use crate::librarian::current_project::CurrentProject;

/// The destination of a link on the derived arm.
// One value lives per call and is matched at once, so the size of the variant costs nothing worth
// a `Box` (as `WriteResolution`).
#[allow(clippy::large_enum_variant)]
enum Dst {
    /// A document of the index.
    Derived(WriteTarget),
    /// A hex id only the old catalog holds: the edge keeps it.
    Old(String),
}

/// The derived arm of `link` on `project`'s checkout: `Ok(None)` when the source, or the
/// destination of a superseding link, is a hex id only the old catalog holds, so the caller runs the
/// old arm.
pub(super) async fn call(
    ctx: &ToolContext,
    project: &CurrentProject,
    a: &Args,
) -> Result<Option<Value>> {
    let superseding = is_superseding(&a.rel);
    let (fresh, resolved) = resolve_many(
        ctx,
        project,
        &[("src_id", &a.src_id), ("dst_id", &a.dst_id)],
    )
    .await?;
    let [src, dst]: [WriteResolution; 2] = resolved
        .try_into()
        .map_err(|_| anyhow::anyhow!("internal: two refs resolved to another count"))?;
    let WriteResolution::Derived(src) = src else {
        return Ok(None);
    };
    if superseding && dst == WriteResolution::OldArm {
        return Ok(None);
    }
    // The destination's `[[key]]` form, or why the line has none, over the index read just made.
    let form = target_form(ctx, project, &fresh, "dst_id", &a.dst_id, &dst)?;
    drop(fresh);
    let dst = match dst {
        WriteResolution::Derived(target) => Dst::Derived(target),
        WriteResolution::OldArm => Dst::Old(old_hex("dst_id", &a.dst_id)?),
    };
    let superseded = match (&dst, superseding) {
        (Dst::Derived(target), true) => Some(target),
        _ => None,
    };

    // 1. The refusals that need no row: nothing has been written when one is returned.
    if let Dst::Old(hex) = &dst {
        if artifact::get(&ctx.catalog.lock(), hex)?.is_none() {
            return Err(LibrarianRecoverableError::new(format!(
                "dst artifact `{hex}` not found"
            )));
        }
    }
    let src_shown = format!("`{}`", src.rel_path);
    // E7b-1 R5: a link with no text home is refused here, before the read-only plan and before a
    // superseding destination's status write: a source that is a shared document, a rel that gives
    // no label, a destination with no `[[key]]` form. `src.abs_path` is the file the line is
    // written into (in a linked worktree, the worktree's own copy), so nothing is forked first.
    refuse_shared_source(ctx, &src.abs_path, &src_shown)?;
    if let Err(why) = label_for_rel(&a.rel) {
        return Err(refuse_unwritable_link(
            &src_shown,
            &format!("rel is not a label: {why}"),
            REL_INSTEAD,
        ));
    }
    if let Err(reason) = &form {
        return Err(refuse_unwritable_link(&src_shown, reason, TARGET_INSTEAD));
    }
    let plan = || plan_line(ctx, &src, &src_shown, &a.rel, &form);
    if let Some(dst) = superseded {
        if super::places_as_entry(ctx, &dst.abs_path)? {
            return Err(superseding_an_entry());
        }
        // The source half, read-only and discarded: a source that cannot take the line refuses
        // before the destination is written. The real plan follows that write, because the two
        // documents can be one file.
        plan()?;
    }

    // 2. The files, with no catalog lock held. From the destination's write on, an error says the
    // destination changed.
    let changed = |e: anyhow::Error| match superseded {
        Some(dst) => note_destination_change(e, &format!("`{}`", dst.rel_path)),
        None => e,
    };
    if let Some(dst) = superseded {
        write_field_to_file(
            ctx,
            &dst.abs_path,
            &dst.rel_path,
            "status",
            &json!("superseded"),
        )?;
    }
    let (written, text_twin) = match plan().map_err(changed)? {
        Twin::Skip(reason) => (Vec::new(), format!("skipped: {reason}")),
        Twin::Write(file) => {
            crate::librarian::util::write_catalogued_file(
                &super::managed_roots(ctx),
                &file.path,
                &file.written,
            )
            .map_err(|e| {
                changed(lower_error(
                    e,
                    &file.path,
                    &src_shown,
                    format!("doc(link): cannot write {src_shown}, so no link was recorded"),
                ))
            })?;
            (vec![(file, &TWIN_WHAT)], "written".to_string())
        }
    };

    // 3. The rows: each end, then the edge. A failure puts the source back.
    let (src_id, dst_id) = record(ctx, &src, &dst, &a.rel, superseding)
        .map_err(|e| changed(undone(&src.rel_path, &written, e)))?;

    // The names may run git; no catalog lock is held.
    Ok(Some(match superseded {
        Some(dst) => {
            let names = dst.names(ctx, project);
            let mut superseded = serde_json::Map::new();
            superseded.insert("id".into(), json!(dst_id));
            superseded.insert("status".into(), json!("superseded"));
            superseded.insert("previous_status".into(), json!(dst.row.status));
            names.put(&mut superseded);
            name_answer(
                &names,
                &dst_id,
                json!({"ok": true, "superseded": superseded, "text_twin": text_twin}),
            )
        }
        None => {
            // A written line has nothing new to tell (the bare status of a no-echo write); a
            // skipped one says why the edge has no text twin.
            let out = if text_twin == "written" {
                json!("ok")
            } else {
                json!({"ok": true, "text_twin": text_twin})
            };
            name_answer(&src.names(ctx, project), &src_id, out)
        }
    }))
}

/// The relation line of `rel` to the destination named `form` (or the reason it has none) in the
/// source `src`, named `shown`, without writing anything. `call` has refused a rel that gives no
/// label and a destination with no form before it plans; the skips here are the second line of
/// defence, and `already present` is the only skip a caller meets.
fn plan_line(
    ctx: &ToolContext,
    src: &WriteTarget,
    shown: &str,
    rel: &str,
    form: &std::result::Result<String, String>,
) -> Result<Twin> {
    let label = match label_for_rel(rel) {
        Ok(label) => label,
        Err(why) => return Ok(Twin::Skip(format!("rel is not a label: {why}"))),
    };
    match form {
        Ok(form) => splice_line(ctx, &src.abs_path, shown, &label, form),
        Err(reason) => Ok(Twin::Skip(reason.clone())),
    }
}

/// The link's rows, from the files as written: each end the index holds through
/// [`ensure_old_row`] (its own transaction), a destination only the old catalog holds by its hex
/// id, then the edge in one short transaction and, for a superseding link, the old arm's
/// best-effort `superseded_by` event on the source. The row ids of the two ends.
fn record(
    ctx: &ToolContext,
    src: &WriteTarget,
    dst: &Dst,
    rel: &str,
    superseding: bool,
) -> Result<(String, String)> {
    let src_facts = OldRowFacts::read(ctx, &src.abs_path, &src.rel_path, "repo")?;
    let dst_facts = match dst {
        Dst::Derived(target) => Ok(OldRowFacts::read(
            ctx,
            &target.abs_path,
            &target.rel_path,
            "repo",
        )?),
        Dst::Old(hex) => Err(hex.clone()),
    };

    let mut cat = ctx.catalog.lock();
    let src_id = ensure_old_row(&mut cat, ctx, &src_facts)?.id;
    let dst_id = match &dst_facts {
        Ok(facts) => ensure_old_row(&mut cat, ctx, facts)?.id,
        Err(hex) => hex.clone(),
    };
    let now = chrono::Utc::now().timestamp_millis();
    let tx = cat.conn.unchecked_transaction()?;
    links::insert_with(&tx, &link_row(&src_id, &dst_id, rel, now))?;
    tx.commit()?;
    if superseding {
        let _ = events::insert(&cat, &superseded_by_event(&src_id, &dst_id, now));
    }
    Ok((src_id, dst_id))
}
