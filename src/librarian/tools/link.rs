use anyhow::Result;
use serde::Deserialize;
use serde_json::Value;

use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::dual_write::{TwinWhat, TwinWrite};
use crate::librarian::catalog::link_text::{is_superseding, splice_relation};
use crate::librarian::catalog::links;

#[derive(Deserialize)]
pub(super) struct Args {
    pub(super) src_id: String,
    pub(super) dst_id: String,
    pub(super) rel: String,
}
/// Argument parse for `link`: pure, no catalog or filesystem access. `call` runs it first, and
/// [`preflight`] runs it alone so a malformed call is refused before anything resolves.
fn parse_args(args: Value) -> Result<Args> {
    serde_json::from_value(args).map_err(|e| {
        super::deser_error(e, "link", "doc(action=\"link\") requires 'src_id', 'dst_id' and 'rel'", "e.g. doc(action=\"link\", src_id=\"<key>\", dst_id=\"<key>\", rel=\"supersedes\"). Each takes a key from find/get, or the 16-hex id where a key cannot name the document. Most citations need no manual link - a citation written in the prose is a rel=\"cites\" edge: a checkout with a derived index reads it from the file, any other once link_scan(write=true) materializes it.")
    })
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// How `doc(link)` names itself and its text in the error that follows a failed catalog write.
pub(super) const TWIN_WHAT: TwinWhat = TwinWhat {
    caller: "doc(link)",
    recorded: "link",
    added: "relation line",
};

/// What `call` does about the relation line in the source document.
pub(super) enum Twin {
    /// A rule leaves the line out, for this reason; the row is still recorded.
    Skip(String),
    /// The source document's new bytes, and the bytes they replace.
    Write(TwinWrite),
}

/// The relation line `**<label>:** <form>` spliced into the document at `path`, named `shown` in
/// every error, without writing anything: [`Twin::Skip`] when the identical line is there already.
/// A document that cannot be read, or whose text cannot take the line, is an error.
/// `link_derived::plan_line` plans the line here.
pub(super) fn splice_line(
    ctx: &ToolContext,
    path: &std::path::Path,
    shown: &str,
    label: &str,
    form: &str,
) -> Result<Twin> {
    // The read goes through the write door's leaf rule: a link is never written through, so it is
    // not read either.
    let text = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx))
        .text_for_write(path)
        .map_err(|e| {
            lower_error(
                e.into_anyhow(),
                path,
                shown,
                format!("doc(link): cannot read {shown}, so no link was recorded"),
            )
        })?;
    match splice_relation(&text, label, form) {
        Ok(None) => Ok(Twin::Skip("already present".to_string())),
        Ok(Some(written)) => Ok(Twin::Write(TwinWrite {
            path: path.to_path_buf(),
            original: text,
            written,
        })),
        Err(e) => Err(LibrarianRecoverableError::new(format!(
            "doc(link): the relation line could not be added to {shown}, so no link was \
             recorded: {e:#}"
        ))),
    }
}

/// `lead`, then the text of the lower layer's error `e` with the document's path replaced by
/// `label` (the read door and the write door write `path.display()` into their text). A hint the
/// lower layer gave stays a hint, scrubbed the same way.
pub(super) fn lower_error(
    e: anyhow::Error,
    path: &std::path::Path,
    label: &str,
    lead: String,
) -> anyhow::Error {
    use crate::librarian::catalog::dual_write::without_path;
    match e.downcast_ref::<LibrarianRecoverableError>() {
        Some(lower) => anyhow::Error::new(LibrarianRecoverableError {
            message: format!("{lead}: {}", without_path(&lower.message, path, label)),
            hint: lower.hint.as_deref().map(|h| without_path(h, path, label)),
            kind: lower.kind,
        }),
        None => LibrarianRecoverableError::new(format!(
            "{lead}: {}",
            without_path(&format!("{e:#}"), path, label)
        )),
    }
}

/// `e` with a sentence that says the destination was already changed. A `supersedes` link writes
/// the destination's `status: superseded` before the source document and the row, so an error
/// after that write must not claim less than happened.
pub(super) fn note_destination_change(e: anyhow::Error, dst_label: &str) -> anyhow::Error {
    let sentence = format!(
        "The destination {dst_label} was already changed to `status: superseded` (the catalog \
         row still says the old status). Repeat the call after fixing the cause: the status \
         write is idempotent."
    );
    crate::librarian::catalog::dual_write::with_sentence(e, &sentence)
}

/// The `artifact_link` row of a link of `rel` from `src_id` to `dst_id`: any spelling the label
/// reader takes as `Supersedes` is stored as the canonical `supersedes`.
pub(super) fn link_row(src_id: &str, dst_id: &str, rel: &str, now: i64) -> links::LinkRow {
    links::LinkRow {
        src_id: src_id.to_string(),
        dst_id: dst_id.to_string(),
        rel: if is_superseding(rel) {
            "supersedes".to_string()
        } else {
            rel.to_string()
        },
        created_at: now,
    }
}

/// The `superseded_by` event a superseding link records, best-effort, on its source `src_id`.
pub(super) fn superseded_by_event(
    src_id: &str,
    dst_id: &str,
    now: i64,
) -> crate::librarian::catalog::events::EventRow {
    crate::librarian::catalog::events::EventRow {
        id: ulid::Ulid::new().to_string(),
        artifact_id: src_id.to_string(),
        kind: "superseded_by".into(),
        payload: serde_json::json!({"target_artifact_id": dst_id}).to_string(),
        anchor_commit: None,
        head_commit: None,
        author: None,
        created_at: now,
    }
}

/// The refusal of a superseding link whose destination is a lifecycle entry: an entry's status is
/// written by `doc(action="update")` alone, which also records it in the entry's log.
pub(super) fn superseding_an_entry() -> anyhow::Error {
    super::entry_status_refusal(
        "set the status with doc(action=\"update\") and cite the successor in the entry body",
    )
}

/// E7b-1 R5 and R6: refuse, before anything is forked or written, a link whose source file at `path`
/// (the file the line will be written into) is a shared document: a ledger, a collection index, or
/// text whose frontmatter does not parse. `shown` names the document, never its path. The read goes
/// through the write door's leaf rule, as [`splice_line`]'s does; a file that cannot be read is not
/// judged here, and the plan that follows gives its own error or skip.
pub(super) fn refuse_shared_source(
    ctx: &ToolContext,
    path: &std::path::Path,
    shown: &str,
) -> Result<()> {
    let Ok(text) =
        crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx)).text_for_write(path)
    else {
        return Ok(());
    };
    match crate::librarian::catalog::event_text::shared_document_refusal(&text) {
        Some(reason) => Err(LibrarianRecoverableError::new(
            crate::librarian::catalog::event_text::refusal_on_shared("doc(link)", shown, reason),
        )),
        None => Ok(()),
    }
}

/// E7b-1 R5: the refusal of a link whose own text cannot be written, with `why` its reason: a rel
/// that gives no label, a destination with no `[[key]]` form. `shown` names the source document;
/// `instead` says what to do.
pub(super) fn refuse_unwritable_link(shown: &str, why: &str, instead: &str) -> anyhow::Error {
    LibrarianRecoverableError::new(format!(
        "doc(link): {shown} is not written: {why}; {instead}"
    ))
}

/// What [`refuse_unwritable_link`] tells for a rel with no label.
pub(super) const REL_INSTEAD: &str =
    "name the relation with words, such as implements or depends_on";
/// What [`refuse_unwritable_link`] tells for a destination with no `[[key]]` form.
pub(super) const TARGET_INSTEAD: &str = "link to a document that has one key";

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a = parse_args(args)?;

    // `src_id` and `dst_id` are the text the caller typed (the door leaves them) and the checkout's
    // derived index names each end. A refusal of the guard or of the resolver is the answer,
    // returned before any file, row or edge changes (E7c-1, R1, R2).
    let project = super::derived_checkout_for_write(ctx)?;
    super::link_derived::call(ctx, project, &a).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// E4d Task 5 (t4m4): the deser hint is static, so it must be true on both paths: a prose
    /// citation is an edge on a derived-index checkout as written, and elsewhere only after
    /// `link_scan(write=true)` materializes it.
    // mutation: drop the clause naming link_scan(write=true) for a checkout without a derived index.
    #[test]
    fn the_deser_hint_says_when_a_prose_citation_becomes_an_edge_on_each_path() {
        let Err(err) = parse_args(serde_json::json!({})) else {
            panic!("an empty link call is refused");
        };
        let text = err
            .downcast::<crate::tools::RecoverableError>()
            .expect("the host RecoverableError")
            .hint()
            .unwrap_or_default()
            .to_string();
        assert!(
            text.contains("derived index") && text.contains("link_scan(write=true)"),
            "{text}"
        );
    }

    /// The same sentence on every kind of error, and a lower layer's hint stays a hint.
    #[test]
    fn the_destination_note_is_added_to_a_recoverable_error_and_to_a_plain_one() {
        let recoverable = note_destination_change(
            LibrarianRecoverableError::with_hint("cannot write the source", "fix the source"),
            "`[[dst]]`",
        );
        let lower = recoverable
            .downcast_ref::<LibrarianRecoverableError>()
            .expect("stays recoverable");
        assert!(
            lower.message.starts_with("cannot write the source"),
            "{lower}"
        );
        assert!(
            lower
                .message
                .contains("`[[dst]]` was already changed to `status: superseded`"),
            "{lower}"
        );
        assert_eq!(lower.hint.as_deref(), Some("fix the source"));

        let plain = note_destination_change(anyhow::anyhow!("disk full"), "`[[dst]]`");
        let text = format!("{plain:#}");
        assert!(text.starts_with("disk full"), "{text}");
        assert!(
            text.contains("`[[dst]]` was already changed to `status: superseded`"),
            "{text}"
        );
    }
}
