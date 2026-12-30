//! Semantic search and indexing tools.

mod detail_level;
pub(crate) mod index;
mod limit;
mod offset;
mod score;
mod search_error;
mod semantic_search;

pub use index::{IndexStatus, IndexVerify};
pub use semantic_search::SemanticSearch;
pub(crate) use semantic_search::{root_index_scope_for, MemberScopeQuery};

#[cfg(test)]
mod semantic_search_wiring_tests;
#[cfg(test)]
mod tests;
// The fixture's `[embeddings] url` needs the HTTP embed transport; the lean lane has none.
#[cfg(all(test, feature = "remote-embed"))]
mod worktree_store_tests;
