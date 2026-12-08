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
    let ignore_patterns = crate::config::project::ProjectConfig::load_or_default(root)
        .map(|c| c.ignored_paths.patterns)
        .unwrap_or_default();
    // The same sync the server runs: a linked worktree builds its delta index.
    let (report, suffix) = crate::agent::project_sync::sync_once_on(
        root.to_path_buf(),
        project_id,
        force,
        ignore_patterns,
        backend,
    )
    .await?;
    Ok(format!("{report}{suffix}"))
}

/// The JSON `index(action='status')` answers for the project at `root`.
pub async fn index_status(root: &Path) -> anyhow::Result<String> {
    run_tool(&crate::tools::semantic::IndexStatus, root).await
}

/// The JSON `index(action='verify')` answers for the project at `root`.
pub async fn index_verify(root: &Path) -> anyhow::Result<String> {
    run_tool(&crate::tools::semantic::IndexVerify, root).await
}

async fn run_tool<T: crate::tools::Tool>(tool: &T, root: &Path) -> anyhow::Result<String> {
    let ctx = crate::cli::tool_ctx::server_tool_ctx(root).await?;
    let out = tool.call(serde_json::json!({}), &ctx).await?;
    Ok(serde_json::to_string_pretty(&out)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retrieval::code_store::VectorBackend;

    /// `project.toml` for a fixture root. The `[embeddings]` url is never answered: the HTTP
    /// embedder is built without contacting it, so a build that embeds fails and one that does
    /// not succeeds. (Only a `remote-embed` build has that transport; the test is gated on it.)
    /// No ambient env decides which embedder runs (docs/conventions/test-env-isolation.md).
    fn project_toml(name: &str) -> String {
        format!(
            "[project]\nname = \"{name}\"\nlanguages = [\"rust\"]\n\n\
             [embeddings]\nmodel = \"fixture-model\"\nurl = \"http://127.0.0.1:9/v1\"\n"
        )
    }

    /// `<tmp>/proj` (main) and `<tmp>/wt` (a linked worktree of it holding `src/a.rs`).
    fn linked_worktree() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("proj");
        let wt = dir.path().join("wt");
        let meta = main.join(".git").join("worktrees").join("wtname");
        std::fs::create_dir_all(&meta).unwrap();
        std::fs::write(meta.join("HEAD"), "ref: refs/heads/feature\n").unwrap();
        std::fs::create_dir_all(main.join(".codescout")).unwrap();
        std::fs::write(main.join(".codescout/project.toml"), project_toml("proj")).unwrap();
        std::fs::create_dir_all(wt.join(".codescout")).unwrap();
        std::fs::create_dir_all(wt.join("src")).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
        std::fs::write(wt.join(".codescout/project.toml"), project_toml("proj-wt")).unwrap();
        std::fs::write(wt.join("src/a.rs"), "fn a() {}\n").unwrap();
        (dir, wt)
    }

    /// In a linked worktree the build is the delta sync (`sync_worktree`), as the server's
    /// build is. Only `sync_worktree` records the dirty set, and it does so before it embeds,
    /// so it is on disk even though the fixture's embedder cannot be reached. `sync_project`,
    /// which the build used to call directly, records none.
    #[cfg(feature = "remote-embed")]
    #[tokio::test]
    async fn cli_index_in_a_linked_worktree_runs_the_delta_sync() {
        let (_dir, wt) = linked_worktree();

        let _ = index_project_on(&wt, false, VectorBackend::SqliteVec).await;

        let state = crate::retrieval::index_state::read_index_state(&wt)
            .expect("a worktree build must record the dirty set for the delta it syncs");
        assert!(
            state.dirty_paths.contains(&"src/a.rs".to_string()),
            "src/a.rs is not in main's index, so it is dirty: {:?}",
            state.dirty_paths
        );
    }
}
