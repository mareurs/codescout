//! `doc(action="event_create")` over the checkout's derived index (E6b Task 10: R10, R17, R19, R26;
//! E8-1a: the text twin is the whole write).
//!
//! The document's `id` and each `also_mutates` item reach the verb as typed (R26) and are resolved
//! over the checkout's derived index in one read ([`resolve_many`]). An id the index does not hold,
//! a hex id included, is refused led by its field (E7c-1, R2).
//!
//! An event is its text twin, an `## Events` section of the document's file, and nothing else: the
//! call writes no row, and the default parent and the intent check read the document's events from
//! the derived index. The order:
//!
//! 1. every refusal that needs no read of the document: the payload checks (`parse_args`), a
//!    `resolves_intent_event_id` on another kind than `verdict`, a kind with no text twin and a
//!    document that code or a harness reads by content ([`refuse_twinless`]: no section is written,
//!    so the event would be recorded nowhere);
//! 2. one writer per document in this process, then the intent check of a `verdict` and the default
//!    parent, both from the derived index of the document's events (R5: an intent of another
//!    document is not found);
//! 3. [`preflight_twin`] (E7b-1 R3) over the document's text: a document that cannot be read, a
//!    shared document (a ledger, a collection index, frontmatter that does not parse) and an
//!    `also_mutates` target with no `[[key]]` form refuse;
//! 4. the file write of the section, the one change the call makes.
//!
//! Every refusal names the document by `rel_path` and has changed nothing. The answer has the keys
//! `event_id`, `parent_event_id`, `anchor_commit`, `head_commit` and `text_twin`. No refusal names
//! an absolute path or `reindex`.

use anyhow::Result;
use serde_json::Value;

use super::event_create::{
    answer, event_text, next_monotonic_id, read_by_a_program_refusal,
    refuse_resolves_on_another_kind, refuse_unresolvable_intent, splice_refusal, write_locks, Args,
};
use super::get_derived::read_fresh;
use super::write_target::{resolve_many, WriteTarget};
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::Fresh;
use crate::librarian::text::event_text::{
    refusal_on_shared, shared_document_refusal, splice_event, twin_kind_refusal, TWIN_KINDS,
};
use crate::librarian::text::twin_write::without_path;

/// A ref of the call, as typed, with the field that carries it.
struct Ref<'a> {
    field: String,
    text: &'a str,
}

/// `event_create` on `project`'s checkout. Every ref is a document of the index, named by key.
pub(super) async fn call(ctx: &ToolContext, project: &CurrentProject, a: &Args) -> Result<Value> {
    let mutates: &[String] = a.also_mutates.as_deref().unwrap_or_default();
    let mut refs = vec![Ref {
        field: "id".to_string(),
        text: &a.artifact_id,
    }];
    refs.extend(mutates.iter().enumerate().map(|(i, text)| Ref {
        field: format!("event.also_mutates[{i}]"),
        text,
    }));
    let pairs: Vec<(&str, &str)> = refs.iter().map(|r| (r.field.as_str(), r.text)).collect();
    let (fresh, resolved) = resolve_many(project, &pairs).await?;
    let mut resolved = resolved.into_iter();
    let target = resolved
        .next()
        .ok_or_else(|| anyhow::anyhow!("internal: the `id` ref resolved to nothing"))?;
    let mutates_refs: Vec<(&Ref<'_>, WriteTarget)> = refs[1..].iter().zip(resolved).collect();
    // The `[[key]]` forms the twin's `mutates` line names the targets by, or why it cannot, over the
    // index read just made.
    let twin_forms = mutates_forms(&fresh, &mutates_refs)?;
    drop(fresh);

    // 1. The refusals that need no read of the document: nothing has been written.
    refuse_resolves_on_another_kind(a)?;
    refuse_twinless(ctx, &target.rel_path, &target.abs_path, &a.kind)?;

    // One writer per document in this process, keyed by the id of the file's own path (M-10).
    let key = crate::librarian::ids::artifact_id_from_abs(&target.abs_path);
    let _write_guard = write_locks().lock_for(&key).lock_owned().await;

    // 2. The intent check and the default parent, from the document's events in the index read
    // under the lock, so a call that waited on the lock sees the event the one before it wrote.
    let parent = parent_of(project, &target.rel_path, a).await?;

    // 3. An event with no text home is refused here, before any byte is written (E7b-1 R3).
    let (text, mutates) = preflight_twin(ctx, &target.rel_path, &target.abs_path, twin_forms)?;

    // 4. The text twin: the one file write.
    let now = chrono::Utc::now().timestamp_millis();
    let id = next_monotonic_id();
    write_twin(
        ctx,
        &target,
        &text,
        &event_text(a, &id, now, parent.clone(), mutates),
    )?;
    Ok(answer(a, &id, parent, "written".to_string()))
}

/// The default parent of the event of `a` on the document `rel_path`: the `parent_event_id` it
/// names, else the newest event of the document in the derived index. A `verdict`'s
/// `resolves_intent_event_id` is checked first ([`refuse_unresolvable_intent`]). Reads the index
/// only when one of the two is asked.
async fn parent_of(project: &CurrentProject, rel_path: &str, a: &Args) -> Result<Option<String>> {
    if a.resolves_intent_event_id.is_none() && a.parent_event_id.is_some() {
        return Ok(a.parent_event_id.clone());
    }
    let rel_path = rel_path.to_string();
    let intent = a.resolves_intent_event_id.clone();
    let explicit = a.parent_event_id.clone();
    read_fresh(project, move |fresh| {
        if let Some(intent) = &intent {
            refuse_unresolvable_intent(&fresh.conn, &rel_path, intent)?;
        }
        if explicit.is_some() {
            return Ok(explicit);
        }
        let newest = query::events_of(&fresh.conn, &rel_path, None, None, None, 1)?;
        Ok(newest.into_iter().next().map(|e| e.event_id))
    })
    .await
}

/// The `[[key]]` form of each `also_mutates` target ([`target_form`]), or the first reason the twin
/// cannot name them.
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

/// R2 (E8-1a): refuse an event that has no text twin to be written as, so it would be recorded
/// nowhere: a kind with no twin ([`twin_kind_refusal`]), and a document that code or a harness reads
/// by content (`read_by_a_program_refusal`). Each refusal names `rel_path` and says what to do
/// instead, before any byte is written.
pub(super) fn refuse_twinless(
    ctx: &ToolContext,
    rel_path: &str,
    path: &std::path::Path,
    kind: &str,
) -> Result<()> {
    let shown = format!("`{rel_path}`");
    if let Some(reason) = twin_kind_refusal(kind) {
        return Err(LibrarianRecoverableError::new(format!(
            "event_create: {shown} is not written: {reason}; {}",
            twin_kind_remedy(ctx, path, kind)?
        )));
    }
    if let Some(reason) = read_by_a_program_refusal(ctx, path) {
        return Err(LibrarianRecoverableError::new(format!(
            "event_create: {shown} is not written: {reason}; record the event on a document no \
             program reads"
        )));
    }
    Ok(())
}

/// What to do instead of recording an event of `kind`, a kind with no text twin.
fn twin_kind_remedy(ctx: &ToolContext, path: &std::path::Path, kind: &str) -> Result<String> {
    Ok(match kind {
        "status_change" | "field_patch" => {
            "change a status or a field with doc(action=\"update\")".to_string()
        }
        // This document is the superseded end of the link. A lifecycle entry takes no superseding
        // link: its status is set by update and the successor is cited in its body.
        "superseded_by" if super::places_as_entry(ctx, path)? => {
            "set the status with doc(action=\"update\") and cite the successor in the entry body"
                .to_string()
        }
        "superseded_by" => "doc(action=\"link\", rel=\"supersedes\", src_id=<the newer document>, \
             dst_id=<this document>) supersedes it"
            .to_string(),
        _ => format!("record an event of kind {}", TWIN_KINDS.join(", ")),
    })
}

/// E7b-1 R3: refuse, for an event with a text twin ([`refuse_twinless`] has judged its kind and the
/// path), a document the twin cannot be written into, each refusal naming `rel_path`: a document
/// that cannot be read, a shared document ([`refusal_on_shared`]), an `also_mutates` target with no
/// `[[key]]` form (`forms` an `Err`). Answers the document's text and the forms of the `mutates`
/// line, which [`write_twin`] splices the section into.
pub(super) fn preflight_twin(
    ctx: &ToolContext,
    rel_path: &str,
    path: &std::path::Path,
    forms: std::result::Result<Vec<String>, String>,
) -> Result<(String, Vec<String>)> {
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
    match forms {
        Ok(forms) => Ok((text, forms)),
        Err(reason) => Err(LibrarianRecoverableError::new(format!(
            "event_create: {shown} is not written: {reason}; name the targets of also_mutates by documents that have one key"
        ))),
    }
}

/// Splice the section `section` into the document `target`, whose text `text` [`preflight_twin`]
/// read, and write it. A section that cannot be added or a write that fails is a refusal naming
/// `rel_path`, with the document unchanged. A `reviewed` section that carries no digest gets the
/// digest of `text` (the text its reviewer saw) as `content_sha256`, which freshness compares.
fn write_twin(
    ctx: &ToolContext,
    target: &WriteTarget,
    text: &str,
    section: &crate::librarian::text::event_text::EventText,
) -> Result<()> {
    let shown = format!("`{}`", target.rel_path);
    let path = &target.abs_path;
    let stamped;
    let section = if section.kind == "reviewed"
        && section
            .payload
            .get(crate::librarian::freshness::REVIEWED_DIGEST_KEY)
            .is_none()
        && section.payload.is_object()
    {
        let mut with_digest = section.clone();
        if let Some(map) = with_digest.payload.as_object_mut() {
            map.insert(
                crate::librarian::freshness::REVIEWED_DIGEST_KEY.to_owned(),
                serde_json::Value::String(crate::librarian::text::event_text::content_digest(text)),
            );
        }
        stamped = with_digest;
        &stamped
    } else {
        section
    };
    let written = splice_event(text, section).map_err(splice_refusal)?;
    crate::librarian::util::write_catalogued_file(&super::managed_roots(ctx), path, &written)
        .map_err(|e| {
            LibrarianRecoverableError::new(format!(
                "event_create: cannot write {shown}, so no event was recorded: {}",
                without_path(&format!("{e:#}"), path, &shown)
            ))
        })
}
