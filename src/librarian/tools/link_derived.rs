//! `doc(action="link")` over the checkout's derived index (E6b Task 11: R12, R17, R19, R26, I-1,
//! I-8).
//!
//! `src_id` and `dst_id` reach the verb as typed (R26) and are resolved over the checkout's derived
//! index in one read ([`resolve_many`]). An end the index does not hold, a hex id only the old
//! catalog holds included, is refused led by its field (E7c-1, R2): there is no other store to
//! write through.
//!
//! The order is R17's:
//!
//! 1. every refusal that needs no row: a link with no text home (E7b-1 R5: a source that is a
//!    shared document (a ledger, a collection index, frontmatter that does not parse), a rel that
//!    gives no label, a destination with no `[[key]]` form: a link to a ledger is allowed); a
//!    superseding link to a lifecycle entry (judged by its path, so a rowless entry is refused
//!    too, I-8); then the source half of the relation line planned read-only, so a source that
//!    cannot take the line refuses before the destination is written;
//! 2. the files: a superseding link's destination `status: superseded`
//!    ([`write_field_to_file`]), then the relation line in the source, `[[key]]` of the destination
//!    ([`target_form`]);
//! 3. the answer: no row is written. Each end is named by `WriteTarget::old_id`: a typed hex id
//!    with no row is echoed back; a key resolves to `old_id_for`, the hash of `<checkout>/<rel_path>` (in a
//!    linked worktree, of the main checkout's path, unless the old catalog holds a worktree row).
//!    An error after the destination's status write says the destination already changed (the
//!    write is idempotent).
//!
//! The answer names each document by `key` and `rel_path`, with `id` only where the key cannot
//! address it. No refusal names an absolute path or `reindex`.

use anyhow::Result;
use serde_json::{json, Value};

use super::event_create_derived::target_form;
use super::link::{
    lower_error, note_destination_change, refuse_shared_source, refuse_unwritable_link,
    splice_line, superseding_an_entry, Args, Twin, REL_INSTEAD, TARGET_INSTEAD,
};
use super::update::write_field_to_file;
use super::write_target::{name_answer, resolve_many, FieldRole, WriteTarget};
use super::ToolContext;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::text::link_text::{is_superseding, label_for_rel};

/// `link` on `project`'s checkout. Both ends are documents of the index: an id
/// only the old catalog holds is refused by the resolver (R2).
pub(super) async fn call(ctx: &ToolContext, project: &CurrentProject, a: &Args) -> Result<Value> {
    let superseding = is_superseding(&a.rel);
    let (fresh, resolved) = resolve_many(
        ctx,
        project,
        &[
            ("src_id", FieldRole::Subject, &a.src_id),
            ("dst_id", FieldRole::Reference, &a.dst_id),
        ],
    )
    .await?;
    let [src, dst]: [WriteTarget; 2] = resolved
        .try_into()
        .map_err(|_| anyhow::anyhow!("internal: two refs resolved to another count"))?;
    // The destination's `[[key]]` form, or why the line has none, over the index read just made.
    let form = target_form(&fresh, &dst)?;
    drop(fresh);
    let superseded = superseding.then_some(&dst);

    // 1. The refusals that need no row: nothing has been written when one is returned.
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

    // 2. The files. From the destination's write on, an error says the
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
    let text_twin = match plan().map_err(changed)? {
        Twin::Skip(reason) => format!("skipped: {reason}"),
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
            "written".to_string()
        }
    };

    // 3. The answer: each end by the id of its path. No row is written.
    let (src_id, dst_id) = (&src.old_id, &dst.old_id);

    // The names may run git; no catalog lock is held.
    Ok(match superseded {
        Some(dst) => {
            let names = dst.names(ctx, project);
            let mut superseded = serde_json::Map::new();
            superseded.insert("id".into(), json!(dst_id));
            superseded.insert("status".into(), json!("superseded"));
            superseded.insert("previous_status".into(), json!(dst.row.status));
            names.put(&mut superseded);
            name_answer(
                &names,
                dst_id,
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
            name_answer(&src.names(ctx, project), src_id, out)
        }
    })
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
