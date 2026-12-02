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
        arguments[crate::tools::session_key::PRINCIPAL_ARG_KEY] = serde_json::json!(principal);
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

#[tokio::test]
async fn a_root_survives_the_parents_activate() {
    let (_dir, _other, server, root) = rooted_server().await;
    let third = tempdir().unwrap();
    let next = marked_project(third.path(), "next-marker");
    server.agent.set_principal_root(AGENT_A, root).await;
    // Resident before the activation, which clears the registry.
    read_marker(&server, Some(AGENT_A)).await;

    server.agent.activate(next, None).await.unwrap();

    let child = read_marker(&server, Some(AGENT_A)).await;
    assert!(child.contains("root-marker"), "{child}");
    let parent = read_marker(&server, None).await;
    assert!(parent.contains("next-marker"), "{parent}");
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
    server.agent.set_principal_root("ses_parent", root).await;

    for session in ["ses_parent", "ses_child", "ses_grandchild"] {
        let text = read_marker_in_opencode_session(&server, session).await;
        assert!(text.contains("root-marker"), "{session}: {text}");
    }
    let stranger = read_marker_in_opencode_session(&server, "ses_other").await;
    assert!(stranger.contains("default-marker"), "{stranger}");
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
    pub(crate) seen: std::sync::Mutex<Vec<Option<crate::tools::session_key::Caller>>>,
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
            .push(crate::tools::session_key::current_agent_caller());
        Ok(serde_json::json!("ok"))
    }
}

#[tokio::test]
async fn a_tool_call_can_ask_who_its_agent_caller_is() {
    use crate::tools::session_key::Caller;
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
