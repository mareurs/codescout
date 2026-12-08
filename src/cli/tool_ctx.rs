//! The tool context a CLI command builds to run a server tool in-process.

use std::path::Path;
use std::sync::Arc;

/// A [`crate::tools::ToolContext`] for the project at `root`, built as the server builds one:
/// no progress sink, no peer.
pub(crate) async fn server_tool_ctx(root: &Path) -> anyhow::Result<crate::tools::ToolContext> {
    let agent = crate::agent::Agent::new(Some(root.to_path_buf())).await?;
    Ok(crate::tools::ToolContext {
        agent,
        lsp: crate::lsp::LspManager::new_arc(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    })
}
