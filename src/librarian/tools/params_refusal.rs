//! The refusal every write of augmentation params answers with.
//!
//! Params ledgers live in boxes; codescout does not write the `artifact_augmentation.params`
//! column. The five writers (`append_entry` with an `entry_collection`, `update_entry`, `augment`
//! with `params`, `params_path` or `entry_collection`, `update` with `patch.params`, `create` with
//! `augment.params` or `augment.entry_collection`) each test their own fields and call
//! [`params_write_refusal`] before any write, so nothing is ensured, forked or written first.

use super::LibrarianRecoverableError;

/// The refusal for a params write on `doc`, the `id` the caller passed. One line: what (the
/// codescout does not write augmentation params, for an existing document or a new one), why it
/// matters (an existing ledger must move), and where instead (a box). It names no absolute path.
pub(super) fn params_write_refusal(doc: &str) -> LibrarianRecoverableError {
    LibrarianRecoverableError {
        message: format!(
            "{doc}: codescout does not write augmentation params; \
             move an existing ledger into a box with codescout trackers (the migrating-trackers \
             skill), and record new entries in a box (codescout box <key> add)"
        ),
        hint: None,
        kind: None,
    }
}

/// The sidecar file of the document at `rel_path`, a path below the git root: the repo-relative
/// path its `expects_augmentation:` declaration names.
pub(super) fn sidecar_path_of(rel_path: &str) -> String {
    crate::librarian::augmentation_sidecar::rel_path_for(
        std::path::Path::new(""),
        std::path::Path::new(rel_path),
    )
}

/// The refusal for a write of the augmentation `prompt` of the document at `rel_path`, a path below
/// the git root. One line: what (codescout writes no augmentation), why (the augmentation is a
/// sidecar file), and where instead (that file, named by the `expects_augmentation:` key of the
/// document's frontmatter). It names no absolute path.
pub(super) fn augment_refusal(rel_path: &str) -> LibrarianRecoverableError {
    LibrarianRecoverableError {
        message: format!(
            "{rel_path}: codescout does not write augmentations; an augmentation is the sidecar \
             file {sidecar}, which the document declares with `expects_augmentation: {sidecar}` in \
             its frontmatter: write that file and commit it",
            sidecar = sidecar_path_of(rel_path)
        ),
        hint: None,
        kind: None,
    }
}
