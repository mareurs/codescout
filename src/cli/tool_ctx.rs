//! The tool context a CLI command builds to run a server tool in-process.

use std::path::Path;
use std::sync::Arc;

/// A [`crate::tools::ToolContext`] for the project at `root`, built as the server builds one:
/// no progress sink, no peer. A declared workspace member is keyed by its workspace id.
pub(crate) async fn server_tool_ctx(root: &Path) -> anyhow::Result<crate::tools::ToolContext> {
    tool_ctx_for(
        crate::agent::Agent::new(Some(root.to_path_buf())).await?,
        root,
        true,
    )
    .await
}

/// [`server_tool_ctx`] without the manifest walks, for a tool that reads no member list of its
/// own call (the door's `search_by_description` without a `project_id`). The members are the
/// root and the `[[project]]` entries of `workspace.toml`, and the member id comes from the
/// entries the ancestors declare. A member nobody declares is keyed by its directory name, not
/// by the manifest walk's id (they differ only when two member directories share a name): the
/// walk of every ancestor workspace is seconds, and a linked worktree, which no ancestor
/// declares, would pay it on every call.
pub(crate) async fn lookup_tool_ctx(root: &Path) -> anyhow::Result<crate::tools::ToolContext> {
    tool_ctx_for(
        crate::agent::Agent::new_without_walk(Some(root.to_path_buf())).await?,
        root,
        false,
    )
    .await
}

async fn tool_ctx_for(
    agent: crate::agent::Agent,
    root: &Path,
    walk: bool,
) -> anyhow::Result<crate::tools::ToolContext> {
    // A member opened by its directory is keyed by the id its workspace gives it, as the server
    // and `index_project_on` key it; `Agent::new` saw only the name on disk.
    let member_id = if walk {
        crate::agent::workspace_member_id(root).await
    } else {
        crate::agent::declared_member_id(root).await
    };
    if let Some(id) = member_id {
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

    /// A workspace root with a manifest member the walk finds (`web`), and nothing else.
    fn workspace_with_a_manifest_member() -> (tempfile::TempDir, std::path::PathBuf) {
        let host = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(host.path()).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"home\"\n").unwrap();
        std::fs::create_dir_all(root.join("web")).unwrap();
        std::fs::write(
            root.join("web/package.json"),
            "{\"scripts\": {\"build\": \"tsc\"}}",
        )
        .unwrap();
        (host, root)
    }

    async fn member_ids(ctx: &crate::tools::ToolContext) -> Vec<String> {
        ctx.agent
            .discovered_projects()
            .await
            .into_iter()
            .map(|p| p.id)
            .collect()
    }

    // mutation: make `lookup_tool_ctx` build its agent with `Agent::new`.
    #[tokio::test]
    async fn a_lookup_context_skips_the_manifest_walk_and_the_full_one_does_not() {
        let (_host, root) = workspace_with_a_manifest_member();
        let full = member_ids(&server_tool_ctx(&root).await.unwrap()).await;
        assert!(full.contains(&"web".to_string()), "the control: {full:?}");
        let lookup = member_ids(&lookup_tool_ctx(&root).await.unwrap()).await;
        assert!(!lookup.contains(&"web".to_string()), "{lookup:?}");
    }

    // A member the manifest walk names differently from its directory: two `app` directories,
    // so the walk calls the second `b-app`. Nothing declares it. The lookup context does not walk
    // the ancestors (a linked worktree, which no ancestor declares, would pay the walk of every
    // ancestor, seconds), so it keys the member by its directory name; `server_tool_ctx` keys it
    // by the walk's id.
    // mutation: make `tool_ctx_for` ask `workspace_member_id` when no entry declares the member.
    #[tokio::test]
    async fn a_lookup_context_keys_an_undeclared_member_by_its_directory_name() {
        let host = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(host.path()).unwrap();
        for dir in ["a/app", "b/app"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            std::fs::write(
                root.join(dir).join("package.json"),
                "{\"scripts\": {\"build\": \"tsc\"}}",
            )
            .unwrap();
        }
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            crate::config::workspace::workspace_config_path(&root),
            "[workspace]\nname = \"home\"\n",
        )
        .unwrap();
        let member = root.join("b/app");
        let key = |ctx: crate::tools::ToolContext| async move {
            ctx.agent
                .with_project(|p| Ok(p.project_id().to_string()))
                .await
                .unwrap()
        };
        let full = key(server_tool_ctx(&member).await.unwrap()).await;
        assert_eq!(full, "b-app", "the control: the walk's own id");
        assert_eq!(key(lookup_tool_ctx(&member).await.unwrap()).await, "app");
    }

    // mutation: skip `workspace_member_id` in the lookup context.
    #[tokio::test]
    async fn a_lookup_context_keys_a_declared_member_by_its_workspace_id_too() {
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
        let ctx = lookup_tool_ctx(&member).await.unwrap();
        let id = ctx
            .agent
            .with_project(|p| Ok(p.project_id().to_string()))
            .await
            .unwrap();
        assert_eq!(id, "thecrew-module");
    }
}
