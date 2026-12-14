//! `Agent::new_without_walk` opens a project without the manifest walk of `Agent::new`.
//!
//! On this repository that walk (`discover_projects`, then a language scan of every member) is
//! about 0.3 s of a 5 s `codescout call search_by_description`; the tool's own work is 0.6 s and
//! the rest is `workspace_member_id`'s walk of the ancestor workspaces (`declared_member_id`
//! skips it). A caller that needs no member list skips this walk. What it skips is the manifest
//! walk only: the members a user declared in `workspace.toml` are a file read, so they stay.

use super::*;
use tempfile::tempdir;

/// A workspace root with a manifest member the walk finds, a manifest-less member that
/// `workspace.toml` declares, and the root itself.
fn workspace_with_two_members() -> (tempfile::TempDir, PathBuf) {
    let host = tempdir().unwrap();
    let root = std::fs::canonicalize(host.path()).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"home\"\n").unwrap();
    std::fs::create_dir_all(root.join("web")).unwrap();
    std::fs::write(
        root.join("web/package.json"),
        "{\"scripts\": {\"build\": \"tsc\"}}",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("addon")).unwrap();
    std::fs::write(root.join("addon/addon.py"), "print('x')").unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        crate::config::workspace::workspace_config_path(&root),
        "[workspace]\nname = \"home\"\n\n\
         [[project]]\nid = \"declared-addon\"\nroot = \"addon\"\nlanguages = [\"python\"]\n",
    )
    .unwrap();
    (host, root)
}

async fn member_ids(agent: &Agent) -> Vec<String> {
    let mut ids: Vec<String> = agent
        .discovered_projects()
        .await
        .into_iter()
        .map(|p| p.id)
        .collect();
    ids.sort();
    ids
}

/// The control: the full open finds the manifest member, so the next test's absence is the
/// walk's absence and not a fixture that never held one.
#[tokio::test]
async fn the_full_open_finds_the_manifest_member_and_the_declared_one() {
    let (_host, root) = workspace_with_two_members();
    let agent = Agent::new(Some(root)).await.unwrap();
    let ids = member_ids(&agent).await;
    assert!(ids.contains(&"web".to_string()), "{ids:?}");
    assert!(ids.contains(&"declared-addon".to_string()), "{ids:?}");
}

// mutation: make `new_without_walk` call `Agent::new`.
#[tokio::test]
async fn a_walkless_open_finds_no_manifest_member() {
    let (_host, root) = workspace_with_two_members();
    let agent = Agent::new_without_walk(Some(root)).await.unwrap();
    let ids = member_ids(&agent).await;
    assert!(!ids.contains(&"web".to_string()), "{ids:?}");
}

// mutation: drop the declared-member merge from the walkless path.
#[tokio::test]
async fn a_walkless_open_keeps_a_declared_member() {
    let (_host, root) = workspace_with_two_members();
    let agent = Agent::new_without_walk(Some(root)).await.unwrap();
    let ids = member_ids(&agent).await;
    assert!(ids.contains(&"declared-addon".to_string()), "{ids:?}");
}

// mutation: make `declared_member_id` call `workspace_member_id`'s walk.
#[tokio::test]
async fn a_declared_member_id_is_read_without_the_walk() {
    let (_host, root) = workspace_with_two_members();
    assert_eq!(
        declared_member_id(&root.join("addon")).await.as_deref(),
        Some("declared-addon")
    );
    // `web` is a member only the manifest walk finds: the declared-only read must not see it.
    assert_eq!(declared_member_id(&root.join("web")).await, None);
    // The control: the walking read does.
    assert_eq!(
        workspace_member_id(&root.join("web")).await.as_deref(),
        Some("web")
    );
}

// mutation: skip the synthesized root when no manifest names it.
#[tokio::test]
async fn a_walkless_open_still_has_its_root_project_active() {
    let host = tempdir().unwrap();
    let root = std::fs::canonicalize(host.path()).unwrap();
    let agent = Agent::new_without_walk(Some(root.clone())).await.unwrap();
    assert_eq!(agent.project_root().await, Some(root));
}
