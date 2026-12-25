//! The derived index: a rebuildable view of one commit's markdown, built from git objects (the
//! commit's tree and its first-parent history walk), with the working tree's changed markdown laid
//! over it on request (`worktree`).

pub mod at_commit;
pub mod build;
pub(crate) mod build_lock;
mod changes;
pub mod chunk;
pub mod fanout;
pub(crate) mod foreign;
pub mod guard;
mod history;
pub mod incremental;
pub(crate) mod index_reads;
mod memory_copy;
pub mod query;
pub mod reader;
mod refresh;
pub mod scan;
pub mod schema;
mod seed;
pub mod vectors;
pub mod worktree;

#[cfg(test)]
pub(crate) mod testkit;
