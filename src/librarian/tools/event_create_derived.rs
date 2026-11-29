//! `doc(action="event_create")` over the checkout's derived index (E6b Task 10: R10, R17, R19, R26).
//!
//! The document's `id`, each `also_mutates` item and a `superseded_by` event's
//! `payload.target_artifact_id` reach the verb as typed (R26) and are resolved over the checkout's
//! derived index in one read ([`resolve_many`]). An id the index does not hold, a hex id only the
//! old catalog holds included, is refused led by its field (E7c-1, R2): there is no other store to
//! write through.
//!
//! The order is R17's, with its one named exception:
//!
//! 1. every refusal that needs no row: the payload checks (`parse_args`), a `resolves_intent_event_id`
//!    on another kind than `verdict`, and the field refusals of a `status_change` or `field_patch`
//!    ([`refuse_field_write`]: a lifecycle entry's status, title or tags, judged by its path, so a
//!    rowless entry is refused too, I-8; a field the writer cannot write); and, for a kind with a text
//!    twin, [`preflight_twin`] (E7b-1 R3), after the write guard: a document that cannot be read, a
//!    shared document (a ledger, a collection index, frontmatter that does not parse) and an
//!    `also_mutates` target with no `[[key]]` form refuse; a document that code or a harness reads
//!    by content is skipped, as in step 4;
//! 2. the rows, each through [`ensure_old_row`] in its own transaction: the document and every
//!    nested target the index holds, the foreign-key ends of `events`, `event_edges` and
//!    `artifact_link`. In a linked worktree the row is the one at the worktree path (operator
//!    decision I-1). The rows come before the files because the default parent comes from them
//!    (R17's exception);
//! 3. a short read under the catalog lock: the default parent, then the intent check, the one
//!    refusal that may leave an ensured row behind;
//! 4. the file writes, with no catalog lock held: a `status_change` or `field_patch` through
//!    [`write_field_to_file`], or the text twin of a home document (any but a ledger or a collection
//!    index). The kind with no twin (`twin_kind_refusal`) and the document read by code are skipped
//!    with a reason and the event is still recorded (R10); the refusals of step 1 are checked again
//!    here and skip only after a race;
//! 5. one short transaction: the document's row brought in step with the file written, then the
//!    event's rows. A failure puts back every file written, newest first, and refuses naming
//!    `rel_path`; the ensured rows stay (they name files that exist).
//!
//! The answer has the keys `event_id`, `parent_event_id`, `anchor_commit`, `head_commit` and
//! `text_twin`. No refusal names an absolute path or `reindex`.

use anyhow::Result;
use serde_json::Value;

use super::event_create::{
    answer, event_text, next_monotonic_id, observe, refuse_resolves_on_another_kind,
    refuse_unresolvable_intent, splice_refusal, write_locks, Args, EventRecord, TWIN_WHAT,
};
use super::old_row::{ensure_old_row, refresh_old_row_at, OldRowFacts};
use super::update::{refuse_field_write, write_field_to_file};
use super::write_target::{resolve_many, FieldRole, WriteTarget};
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::dual_write::{without_path, TwinWhat, TwinWrite};
use crate::librarian::catalog::event_text::{
    refusal_on_shared, shared_document_refusal, splice_event, twin_home_refusal, twin_kind_refusal,
};
use crate::librarian::catalog::events;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::Fresh;

/// How the error after a failed catalog write names a `status_change` or `field_patch` file write.
const FIELD_WHAT: TwinWhat = TwinWhat {
    caller: "event_create",
    recorded: "event",
    added: "frontmatter value",
};

/// A ref of the call, as typed, with the field that carries it and the role it plays.
struct Ref<'a> {
    field: String,
    role: FieldRole,
    text: &'a str,
}

/// `event_create` on `project`'s checkout. Every ref is a document of the index: an id only the old
/// catalog holds is refused by the resolver (R2).
pub(super) async fn call(ctx: &ToolContext, project: &CurrentProject, a: &Args) -> Result<Value> {
    let mutates: &[String] = a.also_mutates.as_deref().unwrap_or_default();
    let superseded = (a.kind == "superseded_by")
        .then(|| a.payload.get("target_artifact_id").and_then(Value::as_str))
        .flatten();
    let mut refs = vec![Ref {
        field: "id".to_string(),
        role: FieldRole::Subject,
        text: &a.artifact_id,
    }];
    refs.extend(mutates.iter().enumerate().map(|(i, text)| Ref {
        field: format!("event.also_mutates[{i}]"),
        role: FieldRole::Reference,
        text,
    }));
    refs.extend(superseded.map(|text| Ref {
        field: "event.payload.target_artifact_id".to_string(),
        role: FieldRole::Reference,
        text,
    }));
    let pairs: Vec<(&str, FieldRole, &str)> = refs
        .iter()
        .map(|r| (r.field.as_str(), r.role, r.text))
        .collect();
    let (fresh, resolved) = resolve_many(ctx, project, &pairs).await?;
    let mut resolved = resolved.into_iter();
    let target = resolved
        .next()
        .ok_or_else(|| anyhow::anyhow!("internal: the `id` ref resolved to nothing"))?;
    let nested: Vec<(&Ref<'_>, WriteTarget)> = refs[1..].iter().zip(resolved).collect();
    let (mutates_refs, superseded_ref) = nested.split_at(mutates.len());
    // The `[[key]]` forms the twin's `mutates` line names the targets by, or why it cannot: asked
    // only of a kind that has a twin, over the index read just made.
    let twin_forms = match twin_kind_refusal(&a.kind) {
        Some(_) => Ok(Vec::new()),
        None => mutates_forms(&fresh, mutates_refs)?,
    };
    drop(fresh);

    // 1. The refusals that need no row (N-1): nothing has been written when one is returned.
    refuse_resolves_on_another_kind(a)?;
    let field_write = field_write_of(a);
    if let Some((field, _)) = &field_write {
        refuse_field_write(ctx, &target.abs_path, &target.rel_path, field)?;
    }

    // One writer per document in this process, keyed by the id of the file's own path (M-10).
    let key = crate::librarian::ids::artifact_id_from_abs(&target.abs_path);
    let _write_guard = write_locks().lock_for(&key).lock_owned().await;

    // E7b-1 R3: an event with no text home is refused here, before any row or fork.
    preflight_twin(
        ctx,
        &target.rel_path,
        &target.abs_path,
        &a.kind,
        &twin_forms,
    )?;

    // 2. The rows, each foreign-key end through `ensure_old_row` (its own transaction).
    let rows = ensure_rows(ctx, &target, mutates_refs, superseded_ref)?;

    // 3. The default parent, then the intent check.
    let parent = {
        let cat = ctx.catalog.lock();
        if let Some(intent) = &a.resolves_intent_event_id {
            refuse_unresolvable_intent(&cat, intent)?;
        }
        match &a.parent_event_id {
            Some(p) => Some(p.clone()),
            None => events::latest_for_artifact(&cat, &rows.document)?.map(|e| e.id),
        }
    };
    let now = chrono::Utc::now().timestamp_millis();
    let id = next_monotonic_id();
    let record = EventRecord::new(
        a,
        &rows.document,
        &id,
        now,
        parent.clone(),
        rows.superseded,
        &rows.mutates,
    )?;

    // 4. The file writes, with no catalog lock held.
    let mut written: Vec<(TwinWrite, &TwinWhat)> = Vec::new();
    if let Some((field, value)) = &field_write {
        if let Some(file) =
            write_field_to_file(ctx, &target.abs_path, &target.rel_path, field, value)?
        {
            written.push((file, &FIELD_WHAT));
        }
    }
    let text_twin = match twin(ctx, &target, a, &id, now, parent.clone(), twin_forms) {
        Ok(Twin::Skipped(reason)) => format!("skipped: {reason}"),
        Ok(Twin::Written(file)) => {
            written.push((file, &TWIN_WHAT));
            "written".to_string()
        }
        Err(e) => return Err(undone(&target.rel_path, &written, e)),
    };

    // 5. One short transaction: the document's row in step with the file, then the event's rows.
    let facts = if written.is_empty() {
        None
    } else {
        Some(
            OldRowFacts::read(ctx, &target.abs_path, &target.rel_path, "repo")
                .map_err(|e| undone(&target.rel_path, &written, e))?,
        )
    };
    let recorded = {
        let cat = ctx.catalog.lock();
        record_in_one_transaction(&cat, facts.as_ref(), &record).inspect(|()| {
            observe(&cat, a, &rows.document, now);
        })
    };
    recorded.map_err(|e| undone(&target.rel_path, &written, e))?;
    Ok(answer(a, &id, parent, text_twin))
}

/// The frontmatter field a `status_change` or `field_patch` writes, and its value.
fn field_write_of(a: &Args) -> Option<(String, Value)> {
    match a.kind.as_str() {
        "status_change" => a
            .payload
            .get("to")
            .map(|to| ("status".to_string(), to.clone())),
        "field_patch" => a
            .payload
            .get("field")
            .and_then(Value::as_str)
            .zip(a.payload.get("to"))
            .map(|(field, to)| (field.to_string(), to.clone())),
        _ => None,
    }
}

/// The `[[key]]` form of each `also_mutates` target ([`target_form`]), or the first reason the twin
/// is skipped.
fn mutates_forms(
    fresh: &Fresh,
    refs: &[(&Ref<'_>, WriteTarget)],
) -> Result<std::result::Result<Vec<String>, String>> {
    let mut forms = Vec::with_capacity(refs.len());
    for (_, target) in refs {
        match target_form(fresh, target)? {
            Ok(form) => forms.push(form),
            Err(reason) => return Ok(Err(reason)),
        }
    }
    Ok(Ok(forms))
}

/// The `[[key]]` form that names the target `t` in a line of text, or the reason it has none: a
/// target with no key, or whose key another document holds, has no form that names it alone. Each
/// reason starts `target not nameable: `.
pub(super) fn target_form(
    fresh: &Fresh,
    t: &WriteTarget,
) -> Result<std::result::Result<String, String>> {
    let Some(key) = t.key.as_deref() else {
        return Ok(Err(format!(
            "target not nameable: `{}` has no key",
            t.rel_path
        )));
    };
    let holders = query::documents_with_key(&fresh.conn, key)?.len();
    if holders > 1 {
        return Ok(Err(format!(
            "target not nameable: the key `{key}` of `{}` is held by {holders} documents",
            t.rel_path
        )));
    }
    Ok(Ok(format!("[[{key}]]")))
}

/// E7b-1 R3: for a kind with a text twin, refuse before step 2 an event the twin cannot be written
/// for, so no row-only event is recorded. A document that code or a harness reads by content is the
/// one skip kept ([`twin`] gives its reason, O2); the others refuse, each naming `rel_path`: a
/// document that cannot be read, a shared document ([`refusal_on_shared`]), an `also_mutates` target
/// with no `[[key]]` form (`forms` an `Err`). [`twin`] keeps the same checks as a second line of
/// defence, which only a race can reach.
pub(super) fn preflight_twin(
    ctx: &ToolContext,
    rel_path: &str,
    path: &std::path::Path,
    kind: &str,
    forms: &std::result::Result<Vec<String>, String>,
) -> Result<()> {
    if twin_kind_refusal(kind).is_some()
        || super::event_create::read_by_a_program_refusal(ctx, path).is_some()
    {
        return Ok(());
    }
    let shown = format!("`{rel_path}`");
    let text = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx))
        .text(path)
        .map_err(|e| {
            LibrarianRecoverableError::new(format!(
                "event_create: {shown} is not written: document unreadable: {}",
                without_path(&e.to_string(), path, &shown)
            ))
        })?;
    if let Some(reason) = shared_document_refusal(&text) {
        return Err(LibrarianRecoverableError::new(refusal_on_shared(
            "event_create",
            &shown,
            reason,
        )));
    }
    if let Err(reason) = forms {
        return Err(LibrarianRecoverableError::new(format!(
            "event_create: {shown} is not written: {reason}; name the targets of also_mutates by documents that have one key"
        ))
        );
    }
    Ok(())
}

/// The row ids an event writes, once each foreign-key end has its row.
struct Rows {
    /// `events.artifact_id`.
    document: String,
    /// `event_edges.dst_artifact_id` of each `mutates` edge.
    mutates: Vec<String>,
    /// `artifact_link.dst_id` of a `supersedes` link.
    superseded: Option<String>,
}

/// Give the document and every nested target a row ([`ensure_old_row`], each in its own
/// transaction), from facts read before the catalog lock.
fn ensure_rows(
    ctx: &ToolContext,
    target: &WriteTarget,
    mutates: &[(&Ref<'_>, WriteTarget)],
    superseded: &[(&Ref<'_>, WriteTarget)],
) -> Result<Rows> {
    let facts_of = |t: &WriteTarget| OldRowFacts::read(ctx, &t.abs_path, &t.rel_path, "repo");
    let facts_of_nested = |refs: &[(&Ref<'_>, WriteTarget)]| -> Result<Vec<_>> {
        refs.iter().map(|(_, t)| facts_of(t)).collect()
    };
    let document = facts_of(target)?;
    let mutates = facts_of_nested(mutates)?;
    let superseded = facts_of_nested(superseded)?;

    let mut cat = ctx.catalog.lock();
    let mut ensure =
        |facts: OldRowFacts| -> Result<String> { Ok(ensure_old_row(&mut cat, ctx, &facts)?.id) };
    let document = ensure(document)?;
    let mutates = mutates
        .into_iter()
        .map(&mut ensure)
        .collect::<Result<Vec<_>>>()?;
    let superseded = superseded.into_iter().next().map(ensure).transpose()?;
    Ok(Rows {
        document,
        mutates,
        superseded,
    })
}

/// What became of the text twin.
enum Twin {
    /// The reason the event has no twin; the event is recorded all the same (R10).
    Skipped(String),
    /// The section was written into the document.
    Written(TwinWrite),
}

/// The text twin of the event `id` of `a` in the document `target`, with no catalog lock held: the
/// kind's and the document's rules ([`twin_kind_refusal`], `event_create::read_by_a_program_refusal`,
/// [`twin_home_refusal`]), from the file's text. [`preflight_twin`] has refused what has no home
/// (E7b-1 R3), so a skip here follows a race, except a kind with no twin and a document read by
/// code. The `mutates` line has the forms `forms` (or their skip reason). A document that cannot be
/// read is a reason, named by `rel_path`; a section that cannot be added or a write that fails is a
/// refusal naming `rel_path`.
fn twin(
    ctx: &ToolContext,
    target: &WriteTarget,
    a: &Args,
    id: &str,
    now: i64,
    parent: Option<String>,
    forms: std::result::Result<Vec<String>, String>,
) -> Result<Twin> {
    if let Some(reason) = twin_kind_refusal(&a.kind) {
        return Ok(Twin::Skipped(reason.to_string()));
    }
    if let Some(reason) = super::event_create::read_by_a_program_refusal(ctx, &target.abs_path) {
        return Ok(Twin::Skipped(reason.to_string()));
    }
    let shown = format!("`{}`", target.rel_path);
    let path = &target.abs_path;
    let text =
        match crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx)).text(path) {
            Ok(text) => text,
            Err(e) => {
                return Ok(Twin::Skipped(format!(
                    "document unreadable: {}",
                    without_path(&e.to_string(), path, &shown)
                )))
            }
        };
    if let Some(reason) = twin_home_refusal(&text, &a.kind) {
        return Ok(Twin::Skipped(reason.to_string()));
    }
    let mutates = match forms {
        Ok(forms) => forms,
        Err(reason) => return Ok(Twin::Skipped(reason)),
    };
    let written =
        splice_event(&text, &event_text(a, id, now, parent, mutates)).map_err(splice_refusal)?;
    crate::librarian::util::write_catalogued_file(&super::managed_roots(ctx), path, &written)
        .map_err(|e| {
            LibrarianRecoverableError::new(format!(
                "event_create: cannot write {shown}, so no event was recorded: {}",
                without_path(&format!("{e:#}"), path, &shown)
            ))
        })?;
    Ok(Twin::Written(TwinWrite {
        path: path.clone(),
        original: text,
        written,
    }))
}

/// The one transaction of the event's rows, on the catalog the caller holds: the row at the
/// document's path brought in step with the file written (`facts`, when a file was written), then
/// the event, its link, source and edges.
fn record_in_one_transaction(
    cat: &crate::librarian::catalog::Catalog,
    facts: Option<&OldRowFacts>,
    record: &EventRecord,
) -> Result<()> {
    let tx = cat.conn.unchecked_transaction()?;
    if let Some(facts) = facts {
        refresh_old_row_at(cat, facts)?;
    }
    record.insert(&tx)?;
    tx.commit()?;
    Ok(())
}

/// The error of a step that failed after the files `written` were written: each is put back,
/// newest first, if it still holds this call's bytes ([`TwinWrite::undo`], with no catalog lock
/// held), and the text names the document by `rel`. A refusal stays recoverable with its hint. With
/// nothing written, `e` is returned as it is.
pub(super) fn undone(
    rel: &str,
    written: &[(TwinWrite, &TwinWhat)],
    e: anyhow::Error,
) -> anyhow::Error {
    if written.is_empty() {
        return e;
    }
    let (cause, refusal_hint) = match e.downcast::<LibrarianRecoverableError>() {
        Ok(refusal) => (refusal.message, Some(refusal.hint)),
        Err(e) => (format!("{e:#}"), None),
    };
    let text = written
        .iter()
        .rev()
        .map(|(file, what)| {
            let undone = file.undo(what, &cause).to_string();
            match undone.strip_prefix(what.caller) {
                Some(rest) => format!("{} on `{rel}`{rest}", what.caller),
                None => undone,
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    match refusal_hint {
        Some(hint) => anyhow::Error::new(LibrarianRecoverableError {
            message: text,
            hint,
            kind: None,
        }),
        None => anyhow::anyhow!(text),
    }
}
