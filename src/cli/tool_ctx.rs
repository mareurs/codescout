//! The tool context a CLI command builds to run a server tool in-process.

use std::path::Path;
use std::sync::Arc;

/// A [`crate::tools::ToolContext`] for the project at `root`, built as the server builds one:
/// no progress sink, no peer. A declared workspace member is keyed by its workspace id.
pub(crate) async fn server_tool_ctx(root: &Path) -> anyhow::Result<crate::tools::ToolContext> {
    let agent = crate::agent::Agent::new(Some(root.to_path_buf())).await?;
    // A member opened by its directory is keyed by the id its workspace gives it, as the server
    // and `index_project_on` key it; `Agent::new` saw only the name on disk.
    if let Some(id) = crate::agent::workspace_member_id(root).await {
        agent
            .with_project_at_mut(None, |p| {
                p.config.project.name = id.clone();
                p.member_id = Some(id);
                Ok(())
            })
            .await?;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A workspace declaring a manifest-less member under an id that is not its directory name.
    /// `codescout index -p member` keys its build by that id, so the context a status or verify
    /// reads through must key the same project the same way.
    /// docs/issues/archive/2026-10-31-the-cli-index-keys-a-declared-member-by-its-directory-name-not-its-declared-id.md
    #[tokio::test]
    async fn a_declared_member_is_keyed_by_its_workspace_id() {
        let host = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(host.path()).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"home\"\n").unwrap();
        let member = root.join("remote-fixes/addon");
        std::fs::create_dir_all(&member).unwrap();
        std::fs::write(member.join("addon.py"), "print('x')").unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            crate::config::workspace::workspace_config_path(&root),
            "[workspace]\nname = \"home\"\n\n\
             [[project]]\nid = \"thecrew-module\"\nroot = \"remote-fixes/addon\"\nlanguages = [\"python\"]\n",
        )
        .unwrap();

        let build_side = crate::agent::workspace_member_id(&member).await;
        assert_eq!(build_side.as_deref(), Some("thecrew-module"));

        let ctx = server_tool_ctx(&member).await.unwrap();
        let read_side = ctx
            .agent
            .with_project(|p| Ok(p.project_id().to_string()))
            .await
            .unwrap();
        assert_eq!(Some(read_side), build_side);
    }
}
