//! Tool trait and registry.
//!
//! Each tool is a struct that implements the `Tool` trait. Tools are
//! registered in the MCP server at startup.

mod core;
pub(crate) use core::write_progress;
pub use core::*;

#[cfg(all(test, unix))]
mod backslash_name_tests;
pub mod command_summary;
pub mod config;
pub mod create_file;
pub mod edit_file;
pub(crate) mod edit_repair;
pub mod file_group;
#[cfg(test)]
mod file_group_totals_tests;
pub mod file_page;
pub mod file_summary;
pub(crate) mod format;
pub mod grep;
pub(crate) mod invocation_context;
pub(crate) mod native_provenance_fence;
pub(crate) mod provenance_fence_context;
pub(crate) mod self_path;
pub(crate) mod write_report;

pub mod job_record;
pub mod librarian_adapter;
pub mod library;
pub mod libtest_compact;
pub mod markdown;
pub mod memory;
pub mod onboarding;
pub mod output;
pub mod output_buffer;
/// The `IC-15` action-labelled schema-key probe, shared by every consolidated tool.
///
/// Deliberately NOT under `src/librarian/`: the tools that need it most (`workspace`, `index`,
/// `library`, `edit_file`) are not librarian tools.
#[cfg(test)]
pub(crate) mod param_probe;
pub mod probe;
pub mod read_file;
#[cfg(test)]
pub(crate) mod route_path_tests_util;
pub mod run_command;
pub mod section_coverage;
pub mod semantic;
pub mod symbol;
pub mod tree;
pub use onboarding::Onboarding;
pub use run_command::RunCommand;
pub mod agent_records;
pub(crate) mod anchored_ledger;
pub mod guide;
pub mod guide_ledger;
pub mod guide_rearm;
/// Test instrument: follow an overflow envelope's own recovery hint with a real `read_file`.
#[cfg(test)]
pub(crate) mod hint_probe;

#[cfg(unix)]
pub mod peer;
pub mod rendezvous;

mod trusted_formatter;
