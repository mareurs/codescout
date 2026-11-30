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

/// The refusal for `create` with `augment` on the document at `rel_path`. One line: what (the
/// create writes no augmentation), why (an augmentation is a sidecar file, not a row of a
/// catalog), and where instead (the sidecar file beside the document). It names no absolute path.
pub(super) fn augment_refusal(rel_path: &str) -> LibrarianRecoverableError {
    LibrarianRecoverableError {
        message: format!(
            "{rel_path}: create does not take `augment`; an augmentation is the sidecar file \
             next to the document, so create the document without `augment` and write its \
             sidecar file"
        ),
        hint: None,
        kind: None,
    }
}
