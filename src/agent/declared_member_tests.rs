//! A `[[project]]` entry in `workspace.toml` makes a directory a workspace member, even when
//! the directory holds no build manifest.
//!
//! Before this, `Agent::new` and `Agent::activate` built the member list from the manifest walk
//! alone and read only `discovery_max_depth` and `exclude_projects` from the file, so a declared
//! entry was parsed and then ignored.
//! docs/issues/archive/2026-10-28-a-nested-git-repo-cannot-join-a-workspace-as-a-project-and-pinned-onboarding-mixes-in-the-home-workspace.md

use super::*;
use tempfile::tempdir;

/// A workspace root with one manifest-less directory and a `workspace.toml` declaring it.
fn workspace_declaring_a_manifestless_member() -> (tempfile::TempDir, PathBuf) {
    let host = tempdir().unwrap();
    let root = std::fs::canonicalize(host.path()).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"home\"\n").unwrap();
    std::fs::create_dir_all(root.join("remote-fixes/addon")).unwrap();
    std::fs::write(root.join("remote-fixes/addon/addon.py"), "print('x')").unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        crate::config::workspace::workspace_config_path(&root),
        "[workspace]\nname = \"home\"\n\n\
         [[project]]\nid = \"thecrew-module\"\nroot = \"remote-fixes/addon\"\nlanguages = [\"python\"]\n",
    )
    .unwrap();
    (host, root)
}

#[tokio::test]
async fn startup_lists_a_declared_manifestless_member() {
    let (_host, root) = workspace_declaring_a_manifestless_member();

    let agent = Agent::new(Some(root)).await.unwrap();

    let ids: Vec<String> = agent
        .discovered_projects()
        .await
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert!(
        ids.contains(&"thecrew-module".to_string()),
        "the declared member is missing: {ids:?}"
    );
}

#[tokio::test]
async fn an_ensure_resident_workspace_lists_a_declared_manifestless_member() {
    let (_host, declaring_root) = workspace_declaring_a_manifestless_member();
    let home = tempdir().unwrap();
    let agent = Agent::new(Some(home.path().to_path_buf())).await.unwrap();

    agent.ensure_resident(declaring_root.clone()).await.unwrap();

    let ids: Vec<String> = agent
        .discovered_projects_at(Some(&declaring_root))
        .await
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert!(
        ids.contains(&"thecrew-module".to_string()),
        "the declared member is missing: {ids:?}"
    );
}

/// Probe: a member directory inside the parent's repository, with no `.git` of its own.
/// `Repository::open` does not search upward, so both helpers see no repository there.
#[test]
fn a_member_without_its_own_git_dir_has_no_head_and_no_remote() {
    let (_host, root) = workspace_declaring_a_manifestless_member();
    let repo = git2::Repository::init(&root).unwrap();
    repo.remote("origin", "https://example.invalid/parent.git")
        .unwrap();
    let sig = git2::Signature::now("Test", "test@example.com").unwrap();
    let tree = repo
        .find_tree(repo.index().unwrap().write_tree().unwrap())
        .unwrap();
    repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
        .unwrap();
    let member = root.join("remote-fixes/addon");

    assert!(resolve_head_sha(&root).is_some(), "the parent has a HEAD");
    assert_eq!(resolve_head_sha(&member), None);
    assert!(probe_has_git_remote(&root));
    assert!(!probe_has_git_remote(&member));
}
/// A declared member is keyed in the index and the search store by its declared id, the id
/// `workspace(list_projects)` shows. It was keyed by the directory name, so
/// `semantic_search(project_id=<declared id>)` found nothing.
/// docs/issues/archive/2026-10-29-semantic-search-project-id-takes-the-directory-name-not-the-declared-member-id.md
#[tokio::test]
async fn a_declared_member_is_keyed_by_its_declared_id_not_its_directory_name() {
    let (_host, root) = workspace_declaring_a_manifestless_member();
    let agent = Agent::new(Some(root)).await.unwrap();

    agent
        .activate_within_workspace("thecrew-module")
        .await
        .unwrap();

    let key = agent
        .with_project(|p| Ok(p.project_id().to_string()))
        .await
        .unwrap();
    assert_eq!(key, "thecrew-module");
}
/// A reload of the member's `project.toml` re-reads the name from disk. It must not put the
/// directory name back in place of the declared id.
#[tokio::test]
async fn a_reload_keeps_a_declared_member_keyed_by_its_declared_id() {
    let (_host, root) = workspace_declaring_a_manifestless_member();
    let agent = Agent::new(Some(root.clone())).await.unwrap();
    agent
        .activate_within_workspace("thecrew-module")
        .await
        .unwrap();
    let member = root.join("remote-fixes/addon");
    std::fs::create_dir_all(member.join(".codescout")).unwrap();
    let toml = member.join(".codescout/project.toml");
    std::fs::write(&toml, "[project]\nname = \"addon\"\n").unwrap();

    agent.reload_config_if_project_toml(&toml).await;

    let key = agent
        .with_project(|p| Ok(p.project_id().to_string()))
        .await
        .unwrap();
    assert_eq!(key, "thecrew-module");
}

/// The CLI `index` and `migrate-memories` open a member by its directory. The key they need is
/// the one the workspace above gives it, not the name on disk.
/// docs/issues/archive/2026-10-31-the-cli-index-keys-a-declared-member-by-its-directory-name-not-its-declared-id.md
#[tokio::test]
async fn a_member_opened_by_its_directory_resolves_its_declared_id() {
    let (_host, root) = workspace_declaring_a_manifestless_member();
    let member = root.join("remote-fixes/addon");

    assert_eq!(
        workspace_member_id(&member).await.as_deref(),
        Some("thecrew-module")
    );
}

/// An auto-discovered member has no declared entry. The server still keys it by its workspace
/// id, which is its directory name, so the lookup must answer for it too. The parent must have
/// a `workspace.toml` (onboarding writes one); without it the walk up cannot tell a workspace
/// from any directory that happens to hold a `.codescout`, and the caller keeps its key.
#[tokio::test]
async fn a_discovered_member_resolves_its_directory_name_as_its_id() {
    let host = tempdir().unwrap();
    let root = std::fs::canonicalize(host.path()).unwrap();
    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let member = root.join("mcp-server");
    std::fs::create_dir_all(&member).unwrap();
    std::fs::write(
        member.join("package.json"),
        r#"{"name":"other-name","scripts":{"build":"tsc"}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        crate::config::workspace::workspace_config_path(&root),
        "[workspace]\nname = \"home\"\n",
    )
    .unwrap();

    assert_eq!(
        workspace_member_id(&member).await.as_deref(),
        Some("mcp-server")
    );
}

/// A directory no workspace above lists is not a member, so the caller keeps the key it has.
#[tokio::test]
async fn a_directory_outside_any_workspace_has_no_member_id() {
    let host = tempdir().unwrap();
    let dir = std::fs::canonicalize(host.path()).unwrap().join("lone");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"lone\"\n").unwrap();

    assert_eq!(workspace_member_id(&dir).await, None);
}

/// The workspace root itself is not a member of anything above it.
#[tokio::test]
async fn a_workspace_root_has_no_member_id() {
    let (_host, root) = workspace_declaring_a_manifestless_member();

    assert_eq!(workspace_member_id(&root).await, None);
}

/// The memory tool writes a member's topics under the workspace, and a call pinned to the member's
/// root writes them in the member's own directory. A command that opens the member by its
/// directory must see both, the workspace first.
#[tokio::test]
async fn a_member_opened_by_its_directory_reads_the_memory_files_of_both_layouts() {
    async fn dirs(root: &std::path::Path) -> Vec<PathBuf> {
        let files = project_topic_files(root).await;
        files.dirs().map(PathBuf::from).collect()
    }
    let (_host, root) = workspace_declaring_a_manifestless_member();
    let member = root.join("remote-fixes/addon");
    let own = member.join(".codescout/memories");

    let workspace = root.join(".codescout/projects/thecrew-module/memories");
    assert_eq!(dirs(&member).await, [workspace, own.clone()]);
    assert_eq!(dirs(&root).await, [root.join(".codescout/memories")]);

    std::fs::create_dir_all(member.join(".git")).unwrap();
    assert_eq!(
        dirs(&member).await,
        [own],
        "a member with its own history keeps its own memory"
    );
}

/// The key and the memory directory of a member, looked up from its directory, are those of the
/// server's member list (`resolve_projects`), for each kind of directory of a workspace and for a
/// workspace inside another one.
// mutation: make `member_in` skip `load_declared_projects` or `load_discover_settings`.
#[tokio::test]
async fn a_lookup_from_the_member_agrees_with_the_member_list_of_the_workspace() {
    let host = tempdir().unwrap();
    let root = std::fs::canonicalize(host.path()).unwrap();
    let manifest = |dir: &str| {
        std::fs::create_dir_all(root.join(dir)).unwrap();
        std::fs::write(root.join(dir).join("go.mod"), "").unwrap();
    };
    for dir in [
        "one/app",
        "two/app",
        "own-git",
        "skipped/svc",
        "x/y/too-deep",
        "inner/deep/part",
    ] {
        manifest(dir);
    }
    std::fs::create_dir_all(root.join("own-git/.git")).unwrap();
    for dir in ["plain", "addon", "taken", "inner/.codescout"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        crate::config::workspace::workspace_config_path(&root),
        "exclude_projects = [\"skipped\"]\n\n[workspace]\nname = \"home\"\ndiscovery_max_depth = 2\n\n\
         [[project]]\nid = \"declared\"\nroot = \"addon\"\n\n\
         [[project]]\nid = \"app\"\nroot = \"taken\"\n\n\
         [[project]]\nid = \"renamed\"\nroot = \"one/app\"\n",
    )
    .unwrap();
    let inner = root.join("inner");
    std::fs::write(
        crate::config::workspace::workspace_config_path(&inner),
        "[workspace]\nname = \"inner\"\n",
    )
    .unwrap();

    for (dir, workspace, id) in [
        ("one/app", &root, Some("app")),
        ("two/app", &root, Some("two-app")),
        ("own-git", &root, Some("own-git")),
        ("addon", &root, Some("declared")),
        ("taken", &root, None),
        ("plain", &root, None),
        ("skipped/svc", &root, None),
        ("x/y/too-deep", &root, None),
        ("inner/deep/part", &inner, Some("part")),
    ] {
        let member = root.join(dir);
        let listed = resolve_projects(workspace)
            .await
            .unwrap()
            .into_iter()
            .find(|p| workspace.join(&p.relative_root) == member)
            .map(|p| {
                let memories =
                    crate::workspace::member_memory_dir(workspace, &p.id, Some(&p.relative_root));
                (p.id, memories)
            });
        assert_eq!(listed.as_ref().map(|(id, _)| id.as_str()), id, "{dir}");
        assert_eq!(member_in(&member, true).await, listed, "{dir}");
    }
}
