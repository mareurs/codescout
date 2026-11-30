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

/// What the frontmatter of the document at hand says about its sidecar.
#[derive(Debug, PartialEq)]
pub(super) enum DeclaredSidecar {
    /// No `expects_augmentation:` path: the default sidecar path is the one to declare.
    None,
    /// A path below the repository root.
    Path(String),
    /// A path that leaves the repository root: not a path to write.
    Escapes,
}

/// The sidecar the document text `text` declares in `expects_augmentation:`.
pub(super) fn declared_sidecar_of(text: &str) -> DeclaredSidecar {
    use crate::librarian::augmentation_sidecar::{parse_declaration, Declaration};
    let Some(raw) = crate::librarian::frontmatter::parse(text)
        .ok()
        .and_then(|(fm, _)| fm)
        .and_then(|fm| fm.extra.get("expects_augmentation").cloned())
    else {
        return DeclaredSidecar::None;
    };
    let Declaration::Declared {
        sidecar: Some(path),
    } = parse_declaration(&raw)
    else {
        return DeclaredSidecar::None;
    };
    let p = std::path::Path::new(&path);
    let leaves = p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
    if leaves {
        DeclaredSidecar::Escapes
    } else {
        DeclaredSidecar::Path(path)
    }
}

/// [`augment_refusal`] for an existing document, naming the sidecar its frontmatter declares: the
/// declared path when there is one, else the default path to declare, else (a declared path that
/// leaves the repository) what is true of it. One line; it never echoes an escaping path.
pub(super) fn augment_refusal_for(
    rel_path: &str,
    declared: &DeclaredSidecar,
) -> LibrarianRecoverableError {
    let message = match declared {
        DeclaredSidecar::Path(path) => format!(
            "{rel_path}: codescout does not write augmentations; an augmentation is the sidecar \
             file {path}, which the document declares with `expects_augmentation: {path}`: write \
             that file and commit it"
        ),
        DeclaredSidecar::None => {
            let default = sidecar_path_of(rel_path);
            format!(
                "{rel_path}: codescout does not write augmentations; an augmentation is a sidecar \
                 file the document declares: add `expects_augmentation: {default}` to its \
                 frontmatter, write that file and commit both"
            )
        }
        DeclaredSidecar::Escapes => format!(
            "{rel_path}: codescout does not write augmentations; the sidecar its \
             `expects_augmentation:` declares leaves the repository: declare a path below the \
             repository root, write that file and commit both"
        ),
    };
    LibrarianRecoverableError {
        message,
        hint: None,
        kind: None,
    }
}
