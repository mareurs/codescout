//! The derived arm of `doc(action="append_entry")` (E6b Task 9: R9, R16, R21, R22, R23, O-2).
//!
//! With the write gate open, the ledger's `id` reaches the verb as typed (R26) and is resolved over
//! the checkout's derived index, with its cites, in one index read. A ledger the index does not hold
//! (a hex id only the old catalog holds) takes the old arm unchanged.
//!
//! **A prose ledger** (no `entry_collection`) allocates from its file alone
//! ([`entry_alloc::allocate`]: one past the largest of the body's ids and the committed mark;
//! `entry_reservation` is neither read nor written). Every refusal runs first; then one file write
//! carries the section, its index row and the mark (or the mark alone for a reserve-only call, I-7),
//! with no catalog lock held; then the row work: `ensure_old_row` for the ledger, then one short
//! transaction for the `entry_cite` rows. A failed row write puts the ledger back
//! ([`TwinWrite::undo`]). A section already in the file identical to the call's is adopted and
//! nothing is written (O-2). The checkout write lock `Artifact::call` holds (R22, R27) is what
//! keeps two writers of one ledger from reading the same maximum.
//!
//! **A params ledger** (`entry_collection`) keeps its params in the old catalog (R21, R16): in the
//! main checkout `ensure_old_row` gives the ledger its row (and a declared sidecar's augmentation),
//! an augmentation is required, and the old catalog's `augmentation::append_entry` runs unchanged on
//! that row, its file write under the catalog lock (R21's named exception); in a linked worktree the
//! call is refused naming the main checkout.
//!
//! The answer names the ledger by `key` and `rel_path`, with `artifact_id` only where the key
//! cannot address it ([`super::written_names`]). No refusal names an absolute path or `reindex`.

use anyhow::Result;
use serde_json::{json, Value};

use super::old_row::{ensure_old_row, refuse_catalog_only_in_worktree, OldRowFacts};
use super::write_target::{resolve_in, resolve_many, WriteResolution, WriteTarget};
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::augmentation::{self, PendingSection};
use crate::librarian::catalog::cite_text::{grammar_form_of, with_cites};
use crate::librarian::catalog::dual_write::{document_label, without_path, TwinWhat, TwinWrite};
use crate::librarian::catalog::{artifact, entry_cite};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::Fresh;
use crate::librarian::entry_alloc;

/// What an `append_entry` call asks of the derived arm, once the shared refusals of
/// `append_entry::call` have run.
pub(super) struct Request<'a> {
    /// The ledger's key field, as typed.
    pub id: &'a str,
    pub id_prefix: &'a str,
    pub entry_collection: Option<&'a str>,
    pub entry: Value,
    pub cites: &'a [String],
    pub section: Option<&'a PendingSection>,
}

/// A cite of a derived `append_entry`, resolved ([`resolve_cite`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DerivedCite {
    /// What the `entry_cite` row stores, as the old arm stores it: the 16-hex id as given, the
    /// document's old id for a path, the `<slug>:<local>` text for an entry.
    pub dst_ref: String,
    /// The grammar text the `**Cites:**` line carries: `[[key]]` of a document of the index,
    /// `grammar_form_of` for an old-catalog id or an entry.
    pub form: String,
}

/// The derived arm of `append_entry` on `project`'s checkout: `Ok(None)` when the ledger is a hex
/// id only the old catalog holds, so the caller runs the old arm.
pub(super) async fn call(
    ctx: &ToolContext,
    project: &CurrentProject,
    req: Request<'_>,
) -> Result<Option<Value>> {
    let (fresh, mut resolved) = resolve_many(ctx, project, &[("id", req.id)]).await?;
    let Some(WriteResolution::Derived(target)) = resolved.pop() else {
        return Ok(None);
    };
    match req.entry_collection {
        Some(collection) => {
            drop(fresh);
            append_params(ctx, project, &target, collection, req).map(Some)
        }
        None => append_prose(ctx, project, fresh, &target, req).map(Some),
    }
}

/// Resolve the cite `raw` over the index read `fresh` (R23), in the order the old arm tries its
/// forms (`augmentation::resolve_cite_ref`), with its refusal texts:
///
/// 1. a 16-hex id: a document the index holds ([`resolve_in`]), or a row only the old catalog
///    holds, rendered by `grammar_form_of`; an id that resolves to neither falls through, as the
///    old arm's unknown id does;
/// 2. `<slug>:<local>`: the params entry, through the old catalog's row, as the old arm resolves
///    it;
/// 3. a path: the one document of the index whose path is `raw` or ends in `/<raw>`, byte-exact;
///    none is `did not resolve`, several are `is ambiguous`.
///
/// A document of the index is cited as `[[key]]`; one with no key, or a key another document holds,
/// is refused. Takes the catalog lock only inside each old-catalog read.
pub(crate) fn resolve_cite(
    ctx: &ToolContext,
    project: &CurrentProject,
    fresh: &Fresh,
    raw: &str,
) -> Result<DerivedCite> {
    if raw.len() == 16 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        match resolve_in(ctx, project, fresh, "cites", raw) {
            Ok(WriteResolution::Derived(target)) => {
                return Ok(DerivedCite {
                    dst_ref: raw.to_string(),
                    form: index_form(fresh, &target.rel_path, target.key.as_deref())?,
                });
            }
            Ok(WriteResolution::OldArm) => {
                let cat = ctx.catalog.lock();
                if artifact::get(&cat, raw)?.is_some() {
                    return Ok(DerivedCite {
                        dst_ref: raw.to_string(),
                        form: grammar_form_of(&cat.conn, &project.git_root, raw)?,
                    });
                }
            }
            Err(e) if e.downcast_ref::<LibrarianRecoverableError>().is_some() => {}
            Err(e) => return Err(e),
        }
    }
    if raw.contains(':') {
        let cat = ctx.catalog.lock();
        let dst_ref = augmentation::resolve_cite_ref(&cat.conn, raw)?;
        let form = grammar_form_of(&cat.conn, &project.git_root, &dst_ref)?;
        return Ok(DerivedCite { dst_ref, form });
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
        [doc] => Ok(DerivedCite {
            dst_ref: super::doc_ref::old_id_for(ctx, project, &doc.rel_path)?,
            form: index_form(fresh, &doc.rel_path, doc.key.as_deref())?,
        }),
        [] => Err(augmentation::cite_did_not_resolve(raw)),
        many => Err(augmentation::cite_is_ambiguous(raw, many.len())),
    }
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

/// The prose path: refusals, then one file write, then the rows.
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
    let mut refs = Vec::with_capacity(req.cites.len());
    let mut forms: Vec<String> = Vec::new();
    for raw in req.cites {
        let cite = resolve_cite(ctx, project, &fresh, raw)?;
        if !forms.contains(&cite.form) {
            forms.push(cite.form);
        }
        refs.push(cite.dst_ref);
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
        let text = ledger_text(
            &doc,
            &label,
            req.id_prefix,
            &token,
            &alloc,
            rendered.as_ref(),
        )?;
        write_ledger(ctx, &target.abs_path, &label, &text)?;
        let twin = TwinWrite {
            path: target.abs_path.clone(),
            original: doc,
            written: text,
        };
        record_rows(ctx, target, &token, &refs).map_err(|e| undone(&twin, e))?;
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
        if let Some(note) = augmentation::ledger_key_note(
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

/// `doc` with the mark of `token`'s prefix raised to the allocated number and, with a `section`,
/// the section (and its index row) spliced in: the bytes of the one file write. A refusal here is
/// before any write, in the old allocator's words.
fn ledger_text(
    doc: &str,
    label: &str,
    id_prefix: &str,
    token: &str,
    alloc: &entry_alloc::Allocation,
    section: Option<&PendingSection>,
) -> Result<String> {
    let hw_key = augmentation::entry_high_water_key(id_prefix);
    let mark = alloc.frontmatter_max.map_or(alloc.n, |m| m.max(alloc.n));
    let mut text =
        crate::librarian::frontmatter::upsert_int_line(doc, &hw_key, mark).ok_or_else(|| {
            LibrarianRecoverableError::with_hint(
                format!(
                    "allocate_entry_id: {label} has no frontmatter block to record `{hw_key}` in"
                ),
                "A ledger's high-water mark is COMMITTED state, so the file needs a frontmatter \
                 block to hold it. Add a `---` frontmatter block at the top of the file; the mark \
                 is written there."
                    .to_string(),
            )
        })?;
    if let Some(s) = section {
        text = augmentation::splice_pending_section(
            &text,
            token,
            alloc.heading_level.unwrap_or(2),
            s,
            "allocate_entry_id",
        )?;
    }
    Ok(text)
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

/// The one file write of a derived append, with no catalog lock held.
fn write_ledger(ctx: &ToolContext, path: &std::path::Path, label: &str, text: &str) -> Result<()> {
    #[cfg(test)]
    FILE_WRITES.with(|n| n.set(n.get() + 1));
    crate::librarian::util::write_catalogued_file(&super::managed_roots(ctx), path, text).map_err(
        |e| {
            LibrarianRecoverableError::new(format!(
                "allocate_entry_id: cannot record the high-water mark in {label}: {} — no id was \
                 allocated",
                without_path(&format!("{e:#}"), path, label)
            ))
        },
    )
}

/// The row work after the file write: the ledger's row through [`ensure_old_row`] (its own
/// transaction), then, for a call with cites, one short transaction for the slug and the
/// `entry_cite` rows (`origin='write'`).
fn record_rows(
    ctx: &ToolContext,
    target: &WriteTarget,
    token: &str,
    refs: &[String],
) -> Result<()> {
    let facts = OldRowFacts::read(ctx, &target.abs_path, &target.rel_path, "repo")?;
    let mut cat = ctx.catalog.lock();
    let ensured = ensure_old_row(&mut cat, ctx, &facts)?;
    if refs.is_empty() {
        return Ok(());
    }
    let tx = cat.conn.unchecked_transaction()?;
    let slug = artifact::ensure_slug(&tx, &ensured.id)?;
    let now = chrono::Utc::now().timestamp_millis();
    for dst_ref in refs {
        entry_cite::insert_with(
            &tx,
            &entry_cite::EntryCiteRow {
                src_slug: slug.clone(),
                src_local: token.to_string(),
                dst_ref: dst_ref.clone(),
                rel: "cites".to_string(),
                origin: "write".to_string(),
                created_at: now,
            },
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// The error of a row write that failed after the ledger was written: the ledger is put back if it
/// still holds this call's bytes ([`TwinWrite::undo`], with no catalog lock held), and a refusal
/// stays recoverable with its hint.
fn undone(twin: &TwinWrite, e: anyhow::Error) -> anyhow::Error {
    const WHAT: TwinWhat = TwinWhat {
        caller: "append_entry",
        recorded: "entry",
        added: "entry",
    };
    match e.downcast::<LibrarianRecoverableError>() {
        Ok(refusal) => anyhow::Error::new(LibrarianRecoverableError {
            message: twin.undo(&WHAT, &refusal.message).to_string(),
            hint: refusal.hint,
        }),
        Err(e) => twin.undo(&WHAT, format!("{e:#}")),
    }
}

/// The params path (R21, R16): refused in a linked worktree; in the main checkout the ledger's row
/// through [`ensure_old_row`], an augmentation required, then the old catalog's
/// `augmentation::append_entry` on that row, unchanged.
fn append_params(
    ctx: &ToolContext,
    project: &CurrentProject,
    target: &WriteTarget,
    collection: &str,
    req: Request<'_>,
) -> Result<Value> {
    let rel = target.rel_path.as_str();
    if project.main_root.is_some() {
        return Err(refuse_catalog_only_in_worktree(
            "append_entry",
            rel,
            "a params entry",
        ));
    }
    let facts = OldRowFacts::read(ctx, &target.abs_path, rel, "repo")?;
    let (row_id, outcome) = {
        let mut cat = ctx.catalog.lock();
        let ensured = ensure_old_row(&mut cat, ctx, &facts)?;
        if augmentation::get(&cat, &ensured.id)?.is_none() {
            let address = target.key.as_deref().unwrap_or(&target.old_id);
            return Err(LibrarianRecoverableError::with_hint(
                format!(
                    "doc(action=\"append_entry\") on `{rel}` needs an augmentation with an \
                     entry_collection, and the document has none"
                ),
                format!(
                    "Give it one: doc(action=\"augment\", id=\"{address}\", augment={{\"prompt\": \
                     \"…\", \"entry_collection\": \"…\"}}), or declare a committed sidecar with \
                     expects_augmentation: <path>.yaml. Nothing has been written."
                ),
            ));
        }
        let _armed = super::arm_write_roots(ctx, &cat);
        let outcome = augmentation::append_entry(
            &mut cat,
            &ensured.id,
            collection,
            req.id_prefix,
            req.entry,
            req.cites,
            req.section,
        )?;
        (ensured.id, outcome)
    };
    let mut out = super::append_entry::params_answer(outcome, &row_id);
    if let Some(obj) = out.as_object_mut() {
        obj.remove("artifact_id");
    }
    name_ledger(ctx, project, target, &row_id, &mut out);
    Ok(out)
}

/// Name the ledger in `out` by `key` and `rel_path`, and by `artifact_id` (`id`) only where the key
/// cannot address it ([`super::written_names`]; asked with no catalog lock held, it may run git).
fn name_ledger(
    ctx: &ToolContext,
    project: &CurrentProject,
    target: &WriteTarget,
    id: &str,
    out: &mut Value,
) {
    let (key, rel_path, needs_id) =
        match super::written_names(ctx, project, &target.abs_path, false) {
            Some(names) => (names.key, names.rel_path, names.needs_id),
            None => (
                target.key.clone(),
                target.rel_path.clone(),
                target.key.is_none(),
            ),
        };
    out["key"] = json!(key);
    out["rel_path"] = json!(rel_path);
    if needs_id {
        out["artifact_id"] = json!(id);
    }
}
