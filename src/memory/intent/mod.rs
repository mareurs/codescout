//! Memory by intent: one Rust core behind a thin `memory` tool.
//!
//! `text` holds the pure section functions (string in, string out) that the topic and box
//! paths both build on. `topic` applies one verb to one section of a topic under its write lease.
//! `boxes` applies the box verbs to the entries of a box through the `doc` tool.
//! `decisions` holds the box verbs of the decision timeline (`supersede`, `reaffirm`, and `add`
//! with anchors), which write through the same door and only on the command line.

pub mod boxes;
pub mod decisions;
pub mod text;
pub mod topic;

use crate::tools::RecoverableError;

/// Prefixes a [`RecoverableError`]'s message with the scope it was raised in (`topic `x``, `entry
/// `p` of box `k``), in place, so its guidance, extras and any context around it survive. Any other
/// error passes through unchanged. The section functions never see their scope, so a refusal of
/// theirs names only the section; this puts where they looked on it (the ADR
/// `docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`, mechanism 3).
pub(crate) fn in_scope(scope: &str, mut e: anyhow::Error) -> anyhow::Error {
    if let Some(refusal) = e.downcast_mut::<RecoverableError>() {
        refusal.message = format!("in {scope}: {}", refusal.message);
    }
    e
}
