// Included into `server::tests`: a root per agent, filled in at dispatch.

const AGENT_A: &str = "sess-1/agent-a";

/// The default project (from `make_server`) and a second one, each with a
/// `marker.txt` that says which it is.
async fn rooted_server() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    CodeScoutServer,
    std::path::PathBuf,
) {
    let (default_dir, server) = make_server().await;
    std::fs::write(default_dir.path().join("marker.txt"), "default-marker\n").unwrap();
    let other = tempdir().unwrap();
    let root = marked_project(other.path(), "root-marker");
    (default_dir, other, server, root)
}

fn marked_project(dir: &std::path::Path, marker: &str) -> std::path::PathBuf {
    std::fs::create_dir_all(dir.join(".codescout")).unwrap();
    std::fs::write(dir.join("marker.txt"), format!("{marker}\n")).unwrap();
    std::fs::canonicalize(dir).unwrap()
}

/// One call through the dispatch path, as text. `meta` is the request's `_meta`.
async fn call_as(
    server: &CodeScoutServer,
    tool: &str,
    arguments: serde_json::Value,
    meta: serde_json::Value,
) -> String {
    let req: CallToolRequestParams = serde_json::from_value(serde_json::json!({
        "name": tool,
        "arguments": arguments,
        "_meta": meta,
    }))
    .unwrap();
    let result = server
        .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
        .await
        .unwrap();
    result
        .content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `read_file marker.txt`, stamped with `principal` when there is one.
async fn read_marker(server: &CodeScoutServer, principal: Option<&str>) -> String {
    let mut arguments = serde_json::json!({"path": "marker.txt"});
    if let Some(principal) = principal {
        arguments[crate::session_key::PRINCIPAL_ARG_KEY] = serde_json::json!(principal);
    }
    call_as(server, "read_file", arguments, serde_json::json!({})).await
}

async fn read_marker_in_opencode_session(server: &CodeScoutServer, session: &str) -> String {
    call_as(
        server,
        "read_file",
        serde_json::json!({"path": "marker.txt"}),
        serde_json::json!({"ai.opencode/sessionID": session}),
    )
    .await
}

fn link(state_root: &std::path::Path, child: &str, parent: &str) {
    let dir = state_root.join("state").join("agent_links");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(child), parent).unwrap();
}

#[tokio::test]
async fn an_unpinned_call_resolves_to_the_callers_root() {
    let (dir, _other, server, root) = rooted_server().await;
    server.agent.set_principal_root(AGENT_A, root).await;

    let stamped = read_marker(&server, Some(AGENT_A)).await;
    assert!(stamped.contains("root-marker"), "{stamped}");

    // The same caller, named by a call record instead of a stamp.
    let calls = dir.path().join("state").join("agent_calls");
    std::fs::create_dir_all(&calls).unwrap();
    std::fs::write(calls.join("toolu_root"), AGENT_A).unwrap();
    let recorded = call_as(
        &server,
        "read_file",
        serde_json::json!({"path": "marker.txt"}),
        serde_json::json!({"claudecode/toolUseId": "toolu_root"}),
    )
    .await;
    assert!(recorded.contains("root-marker"), "{recorded}");
}

#[tokio::test]
async fn an_explicit_pin_wins_over_the_callers_root() {
    let (_dir, _other, server, root) = rooted_server().await;
    let third = tempdir().unwrap();
    let pinned = marked_project(third.path(), "pinned-marker");
    server.agent.set_principal_root(AGENT_A, root.clone()).await;

    let text = call_as(
        &server,
        "read_file",
        serde_json::json!({
            "path": "marker.txt",
            "workspace": pinned.to_string_lossy(),
            "dev.codescout.mcp/agentId": AGENT_A,
        }),
        serde_json::json!({}),
    )
    .await;

    assert!(text.contains("pinned-marker"), "{text}");
    assert_eq!(server.agent.principal_root(AGENT_A).await, Some(root));
}

#[tokio::test]
async fn the_parent_keeps_the_default() {
    let (_dir, _other, server, root) = rooted_server().await;
    server.agent.set_principal_root(AGENT_A, root).await;

    for principal in [None, Some("sess-1"), Some("sess-1/agent-b")] {
        let text = read_marker(&server, principal).await;
        assert!(text.contains("default-marker"), "{principal:?}: {text}");
    }
}

/// The server hands the agent its state directory, so a root outlives the process.
#[tokio::test]
async fn a_callers_root_is_saved_under_the_state_directory() {
    let (dir, _other, server, root) = rooted_server().await;
    server.agent.set_principal_root(AGENT_A, root.clone()).await;

    let saved =
        std::fs::read_to_string(dir.path().join("state/agent_roots/sess-1.agent-a")).unwrap();
    assert_eq!(saved, root.to_str().unwrap());
}

#[tokio::test]
async fn a_root_survives_the_parents_activate() {
    let (_dir, _other, server, root) = rooted_server().await;
    let third = tempdir().unwrap();
    let next = marked_project(third.path(), "next-marker");
    server.agent.set_principal_root(AGENT_A, root).await;
    // Resident before the activation, which clears the registry.
    read_marker(&server, Some(AGENT_A)).await;

    server.agent.activate(next).await.unwrap();

    let child = read_marker(&server, Some(AGENT_A)).await;
    assert!(child.contains("root-marker"), "{child}");
    let parent = read_marker(&server, None).await;
    assert!(parent.contains("next-marker"), "{parent}");
}

/// The root is taken at the first call, so a main agent that moves while its subagent runs does
/// not redirect the subagent's later calls, its writes among them.
#[tokio::test]
async fn a_subagent_that_never_activates_keeps_the_root_of_its_first_call() {
    let (dir, _other, server, root) = rooted_server().await;
    let home = std::fs::canonicalize(dir.path()).unwrap();
    let first = read_marker(&server, Some(AGENT_A)).await;
    assert!(first.contains("default-marker"), "{first}");

    server.agent.activate(root).await.unwrap();

    let kept = read_marker(&server, Some(AGENT_A)).await;
    assert!(kept.contains("default-marker"), "{kept}");
    assert_eq!(server.agent.principal_root(AGENT_A).await, Some(home));
    // The main agent and a subagent that starts after the move are at the new default.
    for principal in ["sess-1", "sess-1/agent-late"] {
        let text = read_marker(&server, Some(principal)).await;
        assert!(text.contains("root-marker"), "{principal}: {text}");
    }
    assert_eq!(server.agent.principal_root("sess-1").await, None);
}

/// In OpenCode the root of a child's first call is the one it inherits.
#[tokio::test]
async fn an_opencode_child_keeps_the_inherited_root_of_its_first_call() {
    let (dir, _other, server, root) = rooted_server().await;
    let third = tempdir().unwrap();
    let next = marked_project(third.path(), "next-marker");
    link(dir.path(), "ses_grandchild", "ses_child");
    link(dir.path(), "ses_child", "ses_parent");
    server.agent.set_principal_root("ses_child", root).await;
    read_marker_in_opencode_session(&server, "ses_grandchild").await;

    server.agent.set_principal_root("ses_child", next).await;

    let text = read_marker_in_opencode_session(&server, "ses_grandchild").await;
    assert!(text.contains("root-marker"), "{text}");
}

#[tokio::test]
async fn a_deleted_root_is_refused_not_replaced() {
    let (dir, other, server, root) = rooted_server().await;
    server.agent.set_principal_root(AGENT_A, root.clone()).await;
    // Resident first: a cached entry must not keep a deleted root usable.
    read_marker(&server, Some(AGENT_A)).await;
    drop(other);

    let read = read_marker(&server, Some(AGENT_A)).await;
    assert!(read.contains("this subagent's activated root"), "{read}");
    assert!(read.contains(&root.display().to_string()), "{read}");
    assert!(!read.contains("default-marker"), "{read}");

    let write = call_as(
        &server,
        "create_file",
        serde_json::json!({
            "path": "new.txt", "content": "x",
            "dev.codescout.mcp/agentId": AGENT_A,
        }),
        serde_json::json!({}),
    )
    .await;
    assert!(write.contains("this subagent's activated root"), "{write}");
    assert!(!dir.path().join("new.txt").exists());
    assert!(!root.exists(), "nothing is created at a deleted root");

    // The way out is not refused with it.
    let default_root = dir.path().to_string_lossy().into_owned();
    let activate = call_as(
        &server,
        "workspace",
        serde_json::json!({
            "action": "activate", "path": default_root,
            "dev.codescout.mcp/agentId": AGENT_A,
        }),
        serde_json::json!({}),
    )
    .await;
    assert!(
        !activate.contains("this subagent's activated root"),
        "{activate}"
    );
}

#[tokio::test]
async fn a_root_that_cannot_be_loaded_is_refused_without_quoting_its_config() {
    let (_dir, _other, server, root) = rooted_server().await;
    std::fs::write(
        root.join(".codescout").join("project.toml"),
        "secret = [unclosed\n",
    )
    .unwrap();
    server.agent.set_principal_root(AGENT_A, root).await;

    let text = read_marker(&server, Some(AGENT_A)).await;

    assert!(text.contains("this subagent's activated root"), "{text}");
    assert!(text.contains("project.toml"), "{text}");
    assert!(!text.contains("unclosed"), "{text}");
    assert!(!text.contains("default-marker"), "{text}");
}

#[tokio::test]
async fn an_opencode_child_inherits_its_parents_root() {
    let (dir, _other, server, root) = rooted_server().await;
    link(dir.path(), "ses_grandchild", "ses_child");
    link(dir.path(), "ses_child", "ses_parent");
    server.agent.set_principal_root("ses_child", root).await;

    for session in ["ses_child", "ses_grandchild"] {
        let text = read_marker_in_opencode_session(&server, session).await;
        assert!(text.contains("root-marker"), "{session}: {text}");
    }
    for session in ["ses_parent", "ses_other"] {
        let text = read_marker_in_opencode_session(&server, session).await;
        assert!(text.contains("default-marker"), "{session}: {text}");
    }
}

#[tokio::test]
async fn an_opencode_link_cycle_falls_back_to_the_default() {
    let (dir, _other, server, root) = rooted_server().await;
    link(dir.path(), "ses_a", "ses_b");
    link(dir.path(), "ses_b", "ses_a");
    server.agent.set_principal_root("ses_unrelated", root).await;

    let text = read_marker_in_opencode_session(&server, "ses_a").await;
    assert!(text.contains("default-marker"), "{text}");
}

#[tokio::test]
async fn a_relative_write_lands_under_the_callers_root() {
    let (dir, _other, server, root) = rooted_server().await;
    server.agent.set_principal_root(AGENT_A, root.clone()).await;

    let text = call_as(
        &server,
        "create_file",
        serde_json::json!({
            "path": "new.txt", "content": "from the subagent\n",
            "dev.codescout.mcp/agentId": AGENT_A,
        }),
        serde_json::json!({}),
    )
    .await;

    assert!(root.join("new.txt").exists(), "{text}");
    assert!(!dir.path().join("new.txt").exists(), "{text}");
}

/// Records what `current_agent_caller` answers inside a dispatched call.
#[derive(Default)]
pub(crate) struct CallerProbe {
    pub(crate) seen: std::sync::Mutex<Vec<Option<crate::session_key::Caller>>>,
}

#[async_trait::async_trait]
impl crate::tools::Tool for CallerProbe {
    fn name(&self) -> &str {
        "caller_probe"
    }
    fn description(&self) -> &str {
        "test probe"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({"type": "object"})
    }
    async fn call(
        &self,
        _input: serde_json::Value,
        _ctx: &crate::tools::ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        self.seen
            .lock()
            .unwrap()
            .push(crate::session_key::current_agent_caller());
        Ok(serde_json::json!("ok"))
    }
}

#[tokio::test]
async fn a_tool_call_can_ask_who_its_agent_caller_is() {
    use crate::session_key::Caller;
    let (dir, mut server) = make_server().await;
    let probe = std::sync::Arc::new(CallerProbe::default());
    server.tools.push(probe.clone());
    link(dir.path(), "ses_child", "ses_parent");

    let stamp = |principal: &str| serde_json::json!({"dev.codescout.mcp/agentId": principal});
    let session = |id: &str| serde_json::json!({"ai.opencode/sessionID": id});
    for (arguments, meta) in [
        (stamp(AGENT_A), serde_json::json!({})),
        (stamp("sess-1"), serde_json::json!({})),
        (serde_json::json!({}), session("ses_child")),
        (serde_json::json!({}), session("ses_parent")),
        (serde_json::json!({}), serde_json::json!({})),
    ] {
        call_as(&server, "caller_probe", arguments, meta).await;
    }

    let caller = |key: &str, is_subagent| {
        Some(Caller {
            key: key.to_string(),
            is_subagent,
            root: None,
        })
    };
    assert_eq!(
        *probe.seen.lock().unwrap(),
        vec![
            caller(AGENT_A, true),
            caller("sess-1", false),
            caller("ses_child", true),
            caller("ses_parent", false),
            None,
        ]
    );
}

/// `workspace(action="activate")` made by `principal`.
async fn activate_as(server: &CodeScoutServer, principal: &str, path: &str) -> String {
    call_as(
        server,
        "workspace",
        serde_json::json!({
            "action": "activate", "path": path,
            "dev.codescout.mcp/agentId": principal,
        }),
        serde_json::json!({}),
    )
    .await
}

fn member(dir: &std::path::Path, name: &str) {
    std::fs::create_dir_all(dir.join(name)).unwrap();
    std::fs::write(dir.join(name).join("go.mod"), format!("module {name}\n")).unwrap();
}

#[tokio::test]
async fn a_subagent_activate_leaves_the_default_root_alone() {
    let (dir, _other, server, root) = rooted_server().await;
    let before = server.agent.default_workspace_root().await;
    std::fs::create_dir_all(root.join("nested")).unwrap();
    std::fs::write(root.join("nested").join("marker.txt"), "nested-marker\n").unwrap();

    let text = activate_as(&server, AGENT_A, &root.to_string_lossy()).await;

    assert_eq!(
        server.agent.default_workspace_root().await,
        before,
        "{text}"
    );
    assert_eq!(
        server.agent.principal_root(AGENT_A).await,
        Some(root.clone())
    );
    let child = read_marker(&server, Some(AGENT_A)).await;
    assert!(child.contains("root-marker"), "{child}");
    let parent = read_marker(&server, None).await;
    assert!(parent.contains("default-marker"), "{parent}");
    assert!(!dir.path().join("nested").exists());

    // A relative path is resolved against the caller's own root.
    activate_as(&server, AGENT_A, "nested").await;
    assert_eq!(
        server.agent.principal_root(AGENT_A).await,
        Some(root.join("nested"))
    );
}

#[tokio::test]
async fn a_subagent_activate_replaces_a_dead_root_and_stores_only_a_directory() {
    let (_dir, other, server, root) = rooted_server().await;
    server.agent.set_principal_root(AGENT_A, root.clone()).await;

    let refused = activate_as(&server, AGENT_A, "no-such-dir").await;
    assert!(refused.contains("is not a directory"), "{refused}");
    assert_eq!(server.agent.principal_root(AGENT_A).await, Some(root));

    drop(other);
    let third = tempdir().unwrap();
    let next = marked_project(third.path(), "next-marker");
    activate_as(&server, AGENT_A, &next.to_string_lossy()).await;
    let text = read_marker(&server, Some(AGENT_A)).await;
    assert!(text.contains("next-marker"), "{text}");
}

#[tokio::test]
async fn a_main_activate_stores_no_root() {
    let (_dir, _other, server, root) = rooted_server().await;

    let text = activate_as(&server, "sess-1", &root.to_string_lossy()).await;

    assert_eq!(server.agent.principal_root("sess-1").await, None, "{text}");
    assert_eq!(server.agent.default_workspace_root().await, Some(root));
}

#[tokio::test]
async fn a_subagent_activate_response_says_whom_it_moved() {
    let (_dir, _other, server, root) = rooted_server().await;
    let path = root.to_string_lossy().into_owned();

    let child = activate_as(&server, AGENT_A, &path).await;
    assert!(child.contains("this subagent"), "{child}");
    assert!(!child.contains("every caller"), "{child}");
    assert!(!child.contains("remember to"), "{child}");

    let parent = activate_as(&server, "sess-1", &path).await;
    assert!(parent.contains("every caller"), "{parent}");
}

#[tokio::test]
async fn a_subagent_activate_of_a_workspace_member_is_refused() {
    const REFUSAL: &str =
        "sub-project focus is per server; pass project_id= or workspace= on the calls";
    let (dir, _other, server, root) = rooted_server().await;
    member(dir.path(), "dmember");
    member(&root, "rmember");
    server
        .agent
        .activate(dir.path().to_path_buf())
        .await
        .unwrap();

    // A member of the default workspace, by id and by path.
    let by_path = dir.path().join("dmember").to_string_lossy().into_owned();
    for path in ["dmember", by_path.as_str()] {
        let text = activate_as(&server, AGENT_A, path).await;
        assert!(text.contains(REFUSAL), "{path}: {text}");
    }
    // Refused, so the caller stays where its first call found it.
    let home = std::fs::canonicalize(dir.path()).unwrap();
    assert_eq!(server.agent.principal_root(AGENT_A).await, Some(home));

    // A member of the workspace the caller is rooted at.
    server.agent.set_principal_root(AGENT_A, root.clone()).await;
    for path in ["rmember", "./rmember"] {
        let text = activate_as(&server, AGENT_A, path).await;
        assert!(text.contains(REFUSAL), "{path}: {text}");
    }
    assert_eq!(server.agent.principal_root(AGENT_A).await, Some(root));
}

#[tokio::test]
async fn a_subagent_activate_does_not_rearm_the_status_block() {
    use std::sync::atomic::Ordering::SeqCst;
    let (_dir, _other, server, root) = rooted_server().await;
    let path = root.to_string_lossy().into_owned();

    // Its calls do not consume the once-per-activation gates.
    activate_as(&server, AGENT_A, &path).await;
    let read = read_marker(&server, Some(AGENT_A)).await;
    assert!(!read.contains("paths are relative to"), "{read}");
    assert!(!server.path_note_emitted_since_activation.load(SeqCst));
    assert!(!server.status_block_emitted_since_activation.load(SeqCst));

    // Nor does its activate re-arm them.
    server
        .path_note_emitted_since_activation
        .store(true, SeqCst);
    server
        .status_block_emitted_since_activation
        .store(true, SeqCst);
    activate_as(&server, AGENT_A, &path).await;
    assert!(server.path_note_emitted_since_activation.load(SeqCst));
    assert!(server.status_block_emitted_since_activation.load(SeqCst));
}

/// A project whose every file names it, for the table below.
fn table_project(dir: &std::path::Path, who: &str) {
    std::fs::create_dir_all(dir.join(".codescout").join("memories")).unwrap();
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("marker.txt"), format!("{who}-marker\n")).unwrap();
    std::fs::write(
        dir.join("sub").join("marker.txt"),
        format!("{who}-sub-marker\n"),
    )
    .unwrap();
    std::fs::write(dir.join(format!("only-{who}.txt")), "x\n").unwrap();
    member(dir, &format!("{who}member"));
    std::fs::write(
        dir.join("code.rs"),
        format!("pub fn shared() {{}}\n\npub fn {who}_only() {{}}\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join(".codescout").join("memories").join("note.md"),
        format!("{who}-memory\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join(".codescout").join("workspace.toml"),
        format!("[workspace]\nname = \"{who}-workspace\"\n"),
    )
    .unwrap();
}

/// `search_by_description` is not here: it needs an embedder and a vector store.
#[tokio::test]
async fn every_path_tool_honours_the_callers_root() {
    let (dir, server) = make_server().await;
    let other = tempdir().unwrap();
    let root = std::fs::canonicalize(other.path()).unwrap();
    table_project(dir.path(), "default");
    table_project(&root, "root");
    let library = tempdir().unwrap();
    std::fs::write(
        library.path().join("lib.rs"),
        "pub fn in_root_library() {}\n",
    )
    .unwrap();
    // Discovery runs at activation, so the default is activated again to find its member.
    server
        .agent
        .activate(dir.path().to_path_buf())
        .await
        .unwrap();
    server.agent.ensure_resident(root.clone()).await.unwrap();
    server
        .agent
        .with_project_at_mut(Some(&root), |p| {
            p.library_registry.register(
                "rootlib".to_string(),
                library.path().to_path_buf(),
                "rust".to_string(),
                crate::library::registry::DiscoveryMethod::Manual,
                true,
            );
            Ok(())
        })
        .await
        .unwrap();
    server.agent.set_principal_root(AGENT_A, root.clone()).await;

    let call = |tool: &'static str, mut arguments: serde_json::Value| {
        arguments["dev.codescout.mcp/agentId"] = serde_json::json!(AGENT_A);
        call_as(&server, tool, arguments, serde_json::json!({}))
    };

    // Reads: the answer holds the root's marker and not the default's.
    for (tool, arguments, wanted, unwanted) in [
        (
            "read_file",
            serde_json::json!({"path": "marker.txt"}),
            "root-marker",
            "default-marker",
        ),
        (
            "symbols",
            serde_json::json!({"path": "code.rs"}),
            "root_only",
            "default_only",
        ),
        (
            "symbols",
            serde_json::json!({"name": "in_root_library", "scope": "lib:rootlib"}),
            "lib.rs",
            "not found",
        ),
        (
            "grep",
            serde_json::json!({"pattern": "-marker"}),
            "root-marker",
            "default-marker",
        ),
        (
            "tree",
            serde_json::json!({"path": "."}),
            "only-root.txt",
            "only-default.txt",
        ),
        (
            "run_command",
            serde_json::json!({"command": "cat marker.txt", "cwd": "sub"}),
            "root-sub-marker",
            "default-sub-marker",
        ),
        (
            "memory",
            serde_json::json!({"action": "read", "topic": "note"}),
            "root-memory",
            "default-memory",
        ),
        (
            "workspace",
            serde_json::json!({"action": "status"}),
            "root-workspace",
            "default-workspace",
        ),
        // The project list, which is read apart from the workspace name.
        (
            "workspace",
            serde_json::json!({"action": "status"}),
            "rootmember",
            "defaultmember",
        ),
    ] {
        let text = call(tool, arguments).await;
        assert!(text.contains(wanted), "{tool}: {text}");
        assert!(!text.contains(unwanted), "{tool}: {text}");
    }

    // Writes: the file that changes is the root's.
    let read = |base: &std::path::Path, name: &str| {
        std::fs::read_to_string(base.join(name)).unwrap_or_default()
    };

    let text = call(
        "create_file",
        serde_json::json!({"path": "new.txt", "content": "x\n"}),
    )
    .await;
    assert!(root.join("new.txt").exists(), "create_file: {text}");
    assert!(!dir.path().join("new.txt").exists(), "create_file: {text}");

    let text = call(
        "edit_file",
        serde_json::json!({"path": "marker.txt", "old_string": "marker", "new_string": "edited"}),
    )
    .await;
    assert_eq!(read(&root, "marker.txt"), "root-edited\n", "{text}");
    assert_eq!(read(dir.path(), "marker.txt"), "default-marker\n", "{text}");

    let text = call(
        "edit_code",
        serde_json::json!({
            "path": "code.rs", "symbol": "shared", "action": "replace",
            "body": "pub fn shared() { /* edited */ }",
        }),
    )
    .await;
    assert!(read(&root, "code.rs").contains("edited"), "{text}");
    assert!(!read(dir.path(), "code.rs").contains("edited"), "{text}");
}

/// A rooted caller's observations all go to its root's store, as a pinned call's do.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_rooted_call_is_observed_in_its_root_alone() {
    use crate::observations::store::{enable, read_store, Limits};
    let (dir, _other, server, root) = rooted_server().await;
    for checkout in [dir.path(), root.as_path()] {
        git2::Repository::init(checkout).unwrap();
        enable(checkout).unwrap();
    }
    server.agent.set_principal_root(AGENT_A, root.clone()).await;
    let calls = dir.path().join("state").join("agent_calls");
    std::fs::create_dir_all(&calls).unwrap();
    std::fs::write(calls.join("toolu_observed"), AGENT_A).unwrap();

    let text = call_as(
        &server,
        "read_file",
        serde_json::json!({"path": "marker.txt"}),
        serde_json::json!({"claudecode/toolUseId": "toolu_observed"}),
    )
    .await;
    assert!(text.contains("root-marker"), "{text}");

    let rooted = read_store(&root, Limits::default()).records;
    let events: Vec<_> = rooted.iter().map(|r| r.event.as_str()).collect();
    // Between them, one `dispatch-observed` per dispatch and per write under the root.
    assert_eq!(events.first(), Some(&"request-observed"), "{events:?}");
    assert_eq!(events.last(), Some(&"result-observed"), "{events:?}");
    assert!(events.contains(&"dispatch-observed"), "{events:?}");
    assert!(
        rooted
            .iter()
            .all(|r| !r.diagnostics.iter().any(|d| d == "checkout-mismatch")),
        "{rooted:?}"
    );
    assert!(read_store(dir.path(), Limits::default()).records.is_empty());

    // A caller with no root is observed where it always was.
    read_marker(&server, None).await;
    assert!(!read_store(dir.path(), Limits::default()).records.is_empty());
    assert_eq!(
        read_store(&root, Limits::default()).records.len(),
        rooted.len()
    );
}
