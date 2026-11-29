//! The drift of one spec or plan: which of the anchors it names now hash to another value
//! ([`Reason::AnchorChanged`]) or cannot be hashed ([`Reason::AnchorGone`]). The judge is
//! [`anchor_list_reasons`](crate::librarian::lifecycle::timeline::anchor_list_reasons); this
//! module only gathers the document's anchors.

use crate::librarian::lifecycle::timeline::Reason;

/// The anchors of one document that no longer match the working tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocDrift {
    /// The document, relative to the project root, with `/` separators.
    pub doc: String,
    /// The number of anchors the document carries.
    pub total: usize,
    /// Only [`Reason::AnchorChanged`] and [`Reason::AnchorGone`], in anchor order.
    pub reasons: Vec<Reason>,
}
