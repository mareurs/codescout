//! The derived arm of `doc(action="append_entry")` (E6b Task 9: R9, R16, R21, R22, R23, O-2; E7c-1).
//!
//! The ledger's `id` reaches the verb as typed (R26) and is resolved over the checkout's derived
//! index, with its cites, in one index read. A ledger the index does not hold is refused (R2); a
//! checkout that has not opted in is refused before this arm runs
//! ([`super::derived_checkout_for_write`]).
//!
//! **A prose ledger** allocates from its file alone
//! ([`entry_alloc::allocate`]: one past the largest of the body's ids and the committed mark;
//! `entry_reservation` is neither read nor written). Every refusal runs first; then one file write
//! carries the section, its index row and the mark (or the mark alone for a reserve-only call, I-7),
//! and the call ends: it writes no old-catalog row, whatever its cites. A section already in the
//! file identical to the call's is adopted and nothing is written (O-2). The checkout write lock
//! `Artifact::call` holds (R22, R27) is what keeps two writers of one ledger from reading the same
//! maximum.
//!
//! The answer names the ledger by `key` and `rel_path`, with `artifact_id` only where the key
//! cannot address it ([`super::written_names`]). No refusal names an absolute path or `reindex`.

use anyhow::Result;
use serde_json::{json, Value};

use super::doc_ref::{resolve_for_read, ReadResolution};
use super::write_target::{resolve_many, FieldRole, WriteTarget};
use super::{LibrarianRecoverableError, RefusalKind, ToolContext};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::Fresh;
use crate::librarian::entry_alloc;
use crate::librarian::text::cites::with_cites;
use crate::librarian::text::entry_section::{self, PendingSection};
use crate::librarian::text::twin_write::{
    document_label, entry_text, entry_write_failed, without_path,
};

/// The caller name the allocation refusals open with (`allocate_entry_id: …`): the usage log reads
/// it to classify a ledger that declares no prefix (`usage::db`).
const ALLOCATOR: &str = "allocate_entry_id";

/// What an `append_entry` call asks of the derived arm, once the shared refusals of
/// `append_entry::call` have run.
pub(super) struct Request<'a> {
    /// The ledger's key field, as typed.
    pub id: &'a str,
    pub id_prefix: &'a str,
    pub entry: Value,
    pub cites: &'a [String],
    pub section: Option<&'a PendingSection>,
}

/// The derived arm of `append_entry` on `project`'s checkout: the ledger `req.id` names is resolved
/// over the index ([`resolve_many`]; a refusal there is the answer), then [`append_prose`] runs.
pub(super) async fn call(
    ctx: &ToolContext,
    project: &CurrentProject,
    req: Request<'_>,
) -> Result<Value> {
    let (fresh, mut resolved) =
        resolve_many(ctx, project, &[("id", FieldRole::Subject, req.id)]).await?;
    let target = resolved
        .pop()
        .ok_or_else(|| anyhow::anyhow!("internal: the resolver answered no ledger"))?;
    append_prose(ctx, project, fresh, &target, req)
}

/// Resolve the cite `raw` over the index read `fresh` (R23) to the grammar text its `**Cites:**`
/// line carries, trying two forms:
///
/// 1. a 16-hex id ([`cite_by_id`]): a document the index holds; any other id is refused, led by
///    the field, with what to cite instead (R2) and never falls through to the path form;
/// 2. a path: the one document of the index whose path is `raw` or ends in `/<raw>`, byte-exact;
///    none is `did not resolve`, several are `is ambiguous`. A value with a `:` (`<slug>:<local>`
///    included) is a path here and finds no document.
///
/// A document of the index is cited as `[[key]]`; one with no key, or a key another document holds,
/// is refused.
pub(crate) fn resolve_cite(
    ctx: &ToolContext,
    project: &CurrentProject,
    fresh: &Fresh,
    raw: &str,
) -> Result<String> {
    if raw.len() == 16 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return cite_by_id(ctx, project, fresh, raw);
    }
    let root = crate::util::fs::to_forward_slash(&project.git_root);
    let suffix = format!("/{raw}");
    let matches: Vec<query::DocumentRow> = query::documents(&fresh.conn)?
        .into_iter()
        .filter(|doc| {
            let spelled = format!("{root}/{}", doc.rel_path);
            spelled == raw || spelled.ends_with(&suffix)
        })
        .collect();
    match matches.as_slice() {
        [doc] => index_form(fresh, &doc.rel_path, doc.key.as_deref()),
        [] => Err(entry_section::cite_did_not_resolve(raw)),
        many => Err(entry_section::cite_is_ambiguous(raw, many.len())),
    }
}

/// What a caller whose 16-hex cite the index cannot reach cites instead. A key is not a cite
/// form: a document of this checkout is cited by its path ([`resolve_cite`]'s second form).
const CITE_BY_PATH: &str = "Cite a document of this checkout by its repo-relative path (a unique \
                            suffix of it is enough): a 16-hex id names a document only while \
                            this checkout's derived index holds it.";

/// The refusal `e` of the 16-hex cite `raw` ([`cite_by_id`]): a refusal of a hex id the index does
/// not hold (matched by its [`RefusalKind`], never by its words) says the id cannot be cited and
/// gets [`CITE_BY_PATH`]; any other keeps its words and gets [`CITE_BY_PATH`] where it has no hint.
pub(super) fn cite_refusal(raw: &str, e: anyhow::Error) -> anyhow::Error {
    match e.downcast::<LibrarianRecoverableError>() {
        Ok(refusal)
            if matches!(
                refusal.kind,
                Some(RefusalKind::HexNotHeld | RefusalKind::HexNotInIndex)
            ) =>
        {
            LibrarianRecoverableError::with_hint(
                format!(
                    "`cites`: the document with id `{raw}` is not a document of this \
                     checkout's derived index, so it cannot be cited"
                ),
                CITE_BY_PATH,
            )
        }
        Ok(refusal) => anyhow::Error::new(LibrarianRecoverableError {
            hint: refusal.hint.or_else(|| Some(CITE_BY_PATH.to_string())),
            ..refusal
        }),
        Err(e) => e,
    }
}

/// A 16-hex cite: the id of a document the index holds ([`resolve_for_read`]). A
/// refusal is led by `cites` and carries [`CITE_BY_PATH`] where it has no hint of its own: an id
/// only the old catalog holds (R2: a row outside this checkout, or a file the index keeps out) and
/// an id that names no document of this checkout alike.
fn cite_by_id(
    ctx: &ToolContext,
    project: &CurrentProject,
    fresh: &Fresh,
    raw: &str,
) -> Result<String> {
    let resolution =
        resolve_for_read(ctx, project, fresh, "cites", raw).map_err(|e| cite_refusal(raw, e))?;
    let ReadResolution::Checkout(target) = resolution;
    let Some(doc) = query::document_at(&fresh.conn, &target.rel_path)? else {
        anyhow::bail!(
            "internal: the cited document `{}` is not a document of the derived index",
            target.rel_path
        );
    };
    index_form(fresh, &doc.rel_path, doc.key.as_deref())
}

/// `[[key]]` of the document of the index at `rel` whose key is `key`; a document with no key, or
/// whose key another document holds, has no citation that names it alone and is refused.
fn index_form(fresh: &Fresh, rel: &str, key: Option<&str>) -> Result<String> {
    let Some(key) = key else {
        return Err(LibrarianRecoverableError::new(format!(
            "cite refused: `{rel}` has no key, so no citation can name it"
        )));
    };
    let holders = query::documents_with_key(&fresh.conn, key)?;
    if holders.len() > 1 {
        return Err(LibrarianRecoverableError::new(format!(
            "cite refused: `{rel}` cannot be cited: its key `{key}` is held by {} documents ({})",
            holders.len(),
            holders.join(", ")
        )));
    }
    Ok(format!("[[{key}]]"))
}

/// The prose path: refusals, then one file write.
fn append_prose(
    ctx: &ToolContext,
    project: &CurrentProject,
    fresh: Fresh,
    target: &WriteTarget,
    req: Request<'_>,
) -> Result<Value> {
    if req.entry.as_object().is_some_and(|o| !o.is_empty()) {
        return Err(super::append_entry::entry_without_collection_refusal());
    }
    if !req.cites.is_empty() && req.section.is_none() {
        return Err(super::append_entry::cites_without_section_refusal());
    }
    let mut forms: Vec<String> = Vec::new();
    for raw in req.cites {
        let form = resolve_cite(ctx, project, &fresh, raw)?;
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    drop(fresh);

    let label = document_label(&target.abs_path);
    // The id the declaration hint's `doc(update)` reaches the ledger by: its key, else its hex id.
    let address = target.key.clone().unwrap_or_else(|| target.old_id.clone());
    let doc = read_ledger(ctx, &target.abs_path, &label)?;
    let rendered = req.section.map(|s| with_cites(s, &forms));
    let alloc = entry_alloc::allocate(&doc, &label, &address, req.id_prefix, rendered.as_ref())?;
    let token = format!("{}-{}", req.id_prefix, alloc.n);
    if !alloc.adopted {
        // The section's bytes and the allocator's refusals (`entry_text`), built with no lock held.
        let text = entry_text(
            &doc,
            &label,
            req.id_prefix,
            alloc.n,
            rendered.as_ref(),
            true,
            ALLOCATOR,
        )?;
        write_ledger(ctx, &target.abs_path, &label, &text)?;
    }

    let section_written = req.section.is_some();
    let next_step = super::append_entry::prose_next_step(
        &token,
        alloc.heading_level,
        alloc.adopted,
        section_written,
        &compaction_note(&alloc),
    );
    let mut out = json!({
        "id": token,
        "reserved": !section_written,
        "section_written": section_written,
        "body_max": alloc.body_max,
        "frontmatter_max": alloc.frontmatter_max,
        "next_step": next_step,
    });
    if alloc.adopted {
        out["adopted"] = json!(true);
    }
    if !forms.is_empty() {
        out["cites"] = json!(forms);
    }
    if section_written {
        if let Some(note) = entry_section::ledger_key_note(
            &crate::util::fs::to_forward_slash(&target.abs_path),
            &token,
        ) {
            out["key_note"] = json!(note);
        }
    }
    name_ledger(ctx, project, target, &target.old_id, &mut out);
    Ok(out)
}

/// The note that the committed mark alone accounts for the id: it leads the live body, as it does
/// where entries were compacted out to an archive companion. Empty otherwise, and for an adopted
/// section (its id came from the file's section, not from the mark).
fn compaction_note(alloc: &entry_alloc::Allocation) -> String {
    match alloc.frontmatter_max {
        Some(fm) if !alloc.adopted && fm > alloc.body_max.unwrap_or(0) => format!(
            " The committed frontmatter mark ({fm}) alone accounts for this id — it leads the \
             live body ({body}). Expected where entries were compacted out to an archive \
             companion; that is not drift.",
            body = alloc
                .body_max
                .map_or_else(|| "none".to_string(), |b| b.to_string()),
        ),
        _ => String::new(),
    }
}

/// The ledger's text through the write door, read with no lock; a refusal or an io error names the
/// ledger by `label`, never by its path.
fn read_ledger(ctx: &ToolContext, path: &std::path::Path, label: &str) -> Result<String> {
    use crate::librarian::read_door::{ReadDoor, ReadError};
    ReadDoor::new(super::managed_roots(ctx))
        .text_for_write(path)
        .map_err(|e| match e {
            ReadError::Refused(r) => match r.downcast::<LibrarianRecoverableError>() {
                Ok(r) => anyhow::Error::new(LibrarianRecoverableError {
                    message: without_path(&r.message, path, label),
                    hint: r.hint.map(|h| without_path(&h, path, label)),
                    kind: r.kind,
                }),
                Err(r) => anyhow::anyhow!(without_path(&format!("{r:#}"), path, label)),
            },
            ReadError::Io(e) => LibrarianRecoverableError::new(format!(
                "allocate_entry_id: cannot read {label}: {} — the ledger's own body is where the \
                 id maximum is derived from",
                without_path(&e.to_string(), path, label)
            )),
        })
}

#[cfg(test)]
thread_local! {
    /// The ledger writes of this thread's derived appends ([`take_file_writes`]).
    static FILE_WRITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test seam: how many ledger writes the derived arm made on this thread since the last call.
#[cfg(test)]
pub(super) fn take_file_writes() -> usize {
    FILE_WRITES.with(|n| n.replace(0))
}

/// The one file write of a derived append; a failure is the allocator's
/// refusal ([`entry_write_failed`]).
fn write_ledger(ctx: &ToolContext, path: &std::path::Path, label: &str, text: &str) -> Result<()> {
    #[cfg(test)]
    FILE_WRITES.with(|n| n.set(n.get() + 1));
    crate::librarian::util::write_catalogued_file(&super::managed_roots(ctx), path, text)
        .map_err(|e| entry_write_failed(e, path, label, true, ALLOCATOR))
}

/// Name the ledger in `out` by `key` and `rel_path`, and by `artifact_id` (`id`) only where the key
/// cannot address it ([`WriteTarget::names`]; asked with no catalog lock held, it may run git).
pub(super) fn name_ledger(
    ctx: &ToolContext,
    project: &CurrentProject,
    target: &WriteTarget,
    id: &str,
    out: &mut Value,
) {
    let names = target.names(ctx, project);
    out["key"] = json!(names.key);
    out["rel_path"] = json!(names.rel_path);
    if names.needs_id {
        out["artifact_id"] = json!(id);
    }
}
