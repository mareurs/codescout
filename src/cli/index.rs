//! The index run behind `codescout index`, shared with `codescout transcripts sync`.

use std::path::Path;

use crate::retrieval::code_store::VectorBackend;

/// Build or refresh the retrieval index of the project at `root`; returns the printed report.
pub async fn index_project(root: &Path, force: bool) -> anyhow::Result<String> {
    index_project_on(root, force, VectorBackend::resolve()).await
}

/// [`index_project`] on a named vector backend instead of the one the environment selects.
pub async fn index_project_on(
    root: &Path,
    force: bool,
    backend: VectorBackend,
) -> anyhow::Result<String> {
    // Resolve project_id via Agent activation, then drive the
    // retrieval-stack sync directly. Mirrors the MCP `index(action='build')`
    // path (src/tools/semantic/index.rs), minus the background spawn.
    let agent = crate::agent::Agent::new(Some(root.to_path_buf())).await?;
    let project_id = agent
        .with_project(|p| Ok(p.project_id().to_string()))
        .await?;
    // A member opened by its directory is keyed by the id the workspace above gives it,
    // as the server keys it; `Agent::new` saw only the name on disk.
    let project_id = crate::agent::workspace_member_id(root)
        .await
        .unwrap_or(project_id);
    let client =
        crate::retrieval::client::RetrievalClient::from_env_on(Some(root), backend).await?;
    let opts = crate::retrieval::sync::SyncOpts {
        force_reindex: force,
        record_index_state: true,
        ignore_patterns: crate::config::project::ProjectConfig::load_or_default(root)
            .map(|c| c.ignored_paths.patterns)
            .unwrap_or_default(),
        ..Default::default()
    };
    let report = client.sync_project(&project_id, root, opts).await?;
    Ok(format!("{report}"))
}
