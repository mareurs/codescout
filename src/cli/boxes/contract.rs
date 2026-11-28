//! The file contract of a collection readme, as the box CLI asks it. The evaluation and the write
//! gate live in [`crate::librarian::lifecycle::file_contract`], where every route reaches them; this
//! module reads the files of `--attach` and maps a gate refusal to a [`Refusal`].

use std::path::{Path, PathBuf};

use super::write::Refusal;
use crate::librarian::lifecycle::file_contract;
pub(super) use crate::librarian::lifecycle::file_contract::{
    binds, evaluate, hashed_names, PlannedFile, StatusWrite,
};
use crate::librarian::lifecycle::schema::CollectionSchema;

/// The files of `--attach` as the write will copy them: each source under its file name, hidden
/// with `--hidden`. A source that cannot be read is left out, so the contract names it missing.
pub(super) fn planned_files(sources: &[PathBuf], hidden: bool) -> Vec<PlannedFile> {
    sources
        .iter()
        .filter_map(|src| {
            Some(PlannedFile {
                name: src.file_name()?.to_str()?.to_string(),
                hidden,
                bytes: std::fs::read(src).ok()?,
            })
        })
        .collect()
}

/// The write gate ([`file_contract::gate_status`]) with its refusal as the CLI's [`Refusal`].
pub(super) fn gate(
    root: &Path,
    schema: &CollectionSchema,
    w: &StatusWrite<'_>,
    planned: &[PlannedFile],
) -> Result<(), Refusal> {
    file_contract::gate_status(root, schema, w, planned).map_err(|r| Refusal {
        reason: r.reason,
        hint: r.hint,
    })
}
