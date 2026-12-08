//! Tracker lifecycle: the pure core that places tracker files under
//! `docs/boxes/<box>/<collection>/`, parses them and checks their status rules, plus `scan`, the one
//! impure entry point (git to list the files, the read door to read them) that feeds the core.

pub mod address;
pub mod anchor;
pub mod anchored;
pub mod box_folder;
pub mod checks;
pub mod collection;
pub mod entry;
pub mod file_contract;
pub mod hashes;
pub mod hot_view;
pub mod layout;
pub mod listing;
pub mod log;
pub mod naming;
pub mod ranking;
pub mod refs;
pub mod relations;
pub mod relayout;
pub mod resident;
pub mod scan;
pub mod schema;
pub mod table;
#[cfg(test)]
pub(crate) mod testkit;
pub mod timeline;
pub mod tree;
pub mod types;
pub mod write;
