//! Tests for `--locked-project` and `--read-only` enforcement on `CodeScoutServer`.

use super::*;
use crate::tools::invocation_context::path_allowed_in_locked_root;
use serde_json::json;

fn call_text(res: &CallToolResult) -> String {
    res.content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.as_str()))
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn read_only_omits_write_tools_and_refuses_direct_write_calls() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("hello.txt"), "hello world\n").unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();

    let state_dir = tempfile::tempdir().unwrap();
    let agent = Agent::new(Some(root.clone())).await.unwrap();
    let lsp = crate::lsp::LspManager::new_arc_with_root(root.clone());
    let env = ServerEnv {
        librarian: test_support::librarian_env(state_dir.path()),
        ..test_support::test_env(state_dir.path())
    };
    let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env)
        .await
        .with_read_only(true);

    let caps = server.current_capabilities().await;
    let advertised: Vec<String> = server
        .advertised_mcp_tools(&caps)
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();
    for forbidden in ["create_file", "edit_code", "edit_file", "run_command"] {
        assert!(
            !advertised.iter().any(|n| n == forbidden),
            "read-only server must omit {forbidden} from tools/list: {advertised:?}"
        );
    }
    assert!(
        advertised.iter().any(|n| n == "read_file"),
        "{advertised:?}"
    );
    assert!(
        advertised.iter().any(|n| n == "workspace"),
        "{advertised:?}"
    );

    // Direct dispatch to write/exec tools and mutating memory/workspace actions is refused.
    for (tool, args) in [
        (
            "create_file",
            json!({"relative_path": "evil.txt", "content": "nope"}),
        ),
        (
            "edit_file",
            json!({"relative_path": "hello.txt", "old_string": "hello", "new_string": "bye"}),
        ),
        (
            "edit_code",
            json!({"relative_path": "hello.txt", "action": "replace", "name_path": "x", "body": "y"}),
        ),
        ("run_command", json!({"command": "echo hi"})),
        (
            "memory",
            json!({"action": "write", "topic": "t", "content": "nope"}),
        ),
        (
            "workspace",
            json!({"action": "activate", "path": root.to_str().unwrap()}),
        ),
    ] {
        let res = server.call_tool_by_name(tool, args).await.unwrap();
        let text = call_text(&res);
        assert!(
            text.contains("--read-only"),
            "expected --read-only refusal for {tool}, got: {text}"
        );
    }
    assert!(!root.join("evil.txt").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("hello.txt")).unwrap(),
        "hello world\n"
    );

    // Read-only calls still succeed.
    let read_res = server
        .call_tool_by_name("read_file", json!({"relative_path": "hello.txt"}))
        .await
        .unwrap();
    let read_text = call_text(&read_res);
    assert!(read_text.contains("hello world"), "{read_text}");

    let status_res = server
        .call_tool_by_name("workspace", json!({"action": "status"}))
        .await
        .unwrap();
    assert!(!call_text(&status_res).contains("--read-only"));
}

#[tokio::test]
async fn locked_project_refuses_foreign_activate_and_pins_workspace_args() {
    let locked_dir = tempfile::tempdir().unwrap();
    let other_dir = tempfile::tempdir().unwrap();
    std::fs::write(locked_dir.path().join("marker.txt"), "FROM_LOCKED\n").unwrap();
    std::fs::write(other_dir.path().join("marker.txt"), "FROM_OTHER\n").unwrap();
    let locked_root = std::fs::canonicalize(locked_dir.path()).unwrap();
    let other_root = std::fs::canonicalize(other_dir.path()).unwrap();

    let state_dir = tempfile::tempdir().unwrap();
    let agent = Agent::new(Some(locked_root.clone())).await.unwrap();
    let lsp = crate::lsp::LspManager::new_arc_with_root(locked_root.clone());
    let env = ServerEnv {
        librarian: test_support::librarian_env(state_dir.path()),
        ..test_support::test_env(state_dir.path())
    };
    let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env)
        .await
        .with_locked_project(locked_root.clone());

    // Activating another project is refused.
    let act = server
        .call_tool_by_name(
            "workspace",
            json!({"action": "activate", "path": other_root.to_str().unwrap()}),
        )
        .await
        .unwrap();
    let act_text = call_text(&act);
    assert!(
        act_text.contains("--locked-project"),
        "expected --locked-project refusal, got: {act_text}"
    );

    // Foreign workspace= pin is overridden to locked_root.
    let read_foreign = server
        .call_tool_by_name(
            "read_file",
            json!({"relative_path": "marker.txt", "workspace": other_root.to_str().unwrap()}),
        )
        .await
        .unwrap();
    let foreign_text = call_text(&read_foreign);
    assert!(foreign_text.contains("FROM_LOCKED"), "{foreign_text}");
    assert!(!foreign_text.contains("FROM_OTHER"), "{foreign_text}");

    // Omitted workspace= pin stays pinned to locked_root.
    let read_omitted = server
        .call_tool_by_name("read_file", json!({"relative_path": "marker.txt"}))
        .await
        .unwrap();
    assert!(call_text(&read_omitted).contains("FROM_LOCKED"));
}

#[test]
fn path_allowed_in_locked_root_filters_outside_hidden_and_gitignored_paths() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();

    let mut init = std::process::Command::new("git");
    init.current_dir(dir.path())
        .args(["init", "-q"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for var in crate::util::git_env::GIT_REDIRECTING_ENV {
        init.env_remove(var);
    }
    assert!(init.status().unwrap().success());

    std::fs::write(dir.path().join(".gitignore"), "ignored.txt\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let normal = dir.path().join("src/lib.rs");
    let hidden_file = dir.path().join(".env");
    let hidden_dir_file = dir.path().join(".codescout/usage.db");
    let ignored = dir.path().join("ignored.txt");
    let external = outside.path().join("secret.rs");
    for p in [&normal, &hidden_file, &hidden_dir_file, &ignored, &external] {
        std::fs::write(p, "x\n").unwrap();
    }
    // Non-existent path containing `..` traversal must never slip past strip_prefix.
    let nonexistent_traversal = dir.path().join("src/../../nonexistent_secret.rs");

    assert!(path_allowed_in_locked_root(dir.path(), &normal));
    assert!(!path_allowed_in_locked_root(dir.path(), &external));
    assert!(!path_allowed_in_locked_root(dir.path(), &hidden_file));
    assert!(!path_allowed_in_locked_root(dir.path(), &hidden_dir_file));
    assert!(!path_allowed_in_locked_root(dir.path(), &ignored));
    assert!(!path_allowed_in_locked_root(
        dir.path(),
        &nonexistent_traversal
    ));
}
