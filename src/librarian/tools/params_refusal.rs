//! The refusal every write of augmentation params answers with.
//!
//! Params ledgers live in boxes; codescout no longer writes the `artifact_augmentation.params`
//! column. The five writers (`append_entry` with an `entry_collection`, `update_entry`, `augment`
//! with `params`, `params_path` or `entry_collection`, `update` with `patch.params`, `create` with
//! `augment.params` or `augment.entry_collection`) each test their own fields and call
//! [`params_write_refusal`] above their arm branch, before any write, so the derived arm and the
//! old arm refuse alike and nothing is ensured, forked or written first.

use super::LibrarianRecoverableError;

/// The refusal for a params write on `doc`, the `id` the caller passed. One line: what (the
/// document keeps its entries in augmentation params, which codescout no longer writes), why it
/// matters (the ledger must move), and where instead (a box). It names no absolute path.
pub(super) fn params_write_refusal(doc: &str) -> LibrarianRecoverableError {
    LibrarianRecoverableError {
        message: format!(
            "{doc} keeps its entries in augmentation params, which codescout no longer writes; \
             move the ledger into a box with codescout trackers (the migrating-trackers skill), \
             and record new entries in a box (codescout box <key> add)"
        ),
        hint: None,
    }
}
