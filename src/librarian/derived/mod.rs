//! The derived index: a rebuildable view of one commit's markdown, built from git objects (the
//! commit's tree and its first-parent history walk), with the working tree's changed markdown laid
//! over it on request (`worktree`).

pub mod build;
pub mod diff;
pub mod guard;
mod history;
pub mod incremental;
pub mod old_catalog;
// Tasks 5 and 6 of Plan E4a (`doc(get)`, `doc(find)`) are the first production callers.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "doc(get) and doc(find) call it from E4a Task 5 on"
    )
)]
pub mod query;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "doc(get) and doc(find) call it from E4a Task 5 on"
    )
)]
pub mod reader;
pub mod scan;
pub mod schema;
pub mod worktree;

#[cfg(test)]
pub(crate) mod testkit;
