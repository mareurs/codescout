//! Test support for the old catalog's worktree overlay: the `rel` of the link from a shadow row to
//! the main row it replaces, which the tests of what a read ignores seed. Nothing reads the
//! overlay: no query looks at a shadow row, a `worktree_of` link or a registration.

/// The `rel` of the link from a shadow row to the main row it replaces.
#[cfg(test)]
pub(crate) const LINEAGE_REL: &str = "worktree_of";
