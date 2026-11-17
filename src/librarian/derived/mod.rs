//! The derived index: a rebuildable view of one commit's markdown, built from git objects (the
//! commit's tree and its first-parent history walk), with the working tree's changed markdown laid
//! over it on request (`worktree`).

pub mod build;
pub mod diff;
pub mod guard;
mod history;
pub mod incremental;
pub mod old_catalog;
pub mod query;
// `doc(get)` and `doc(find)` call the reader; `Fresh::root` and `Fresh::refresh` have no
// production reader yet.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "`Fresh::root` and `Fresh::refresh` have no production reader"
    )
)]
pub mod reader;
pub mod scan;
pub mod schema;
pub mod worktree;

#[cfg(test)]
pub(crate) mod testkit;
