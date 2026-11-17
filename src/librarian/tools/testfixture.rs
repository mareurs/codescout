//! Git fixtures shared by the librarian tool tests: a real repository with one commit, and one
//! with a registered linked worktree, both made by git itself rather than faked; and the context
//! of a session that reads an opted-in checkout's derived index (`plain`, `derived_ctx`).

use std::path::PathBuf;
use tempfile::TempDir;

/// A real git repo with one real commit, so resolution is genuine rather than mocked.
pub(crate) fn git_fixture_with_commit() -> (TempDir, PathBuf, String) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    let repo = git2::Repository::init(&root).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Test").unwrap();
    config.set_str("user.email", "test@test.com").unwrap();
    std::fs::write(root.join("a.txt"), "hello").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(std::path::Path::new("a.txt")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = repo.signature().unwrap();
    let sha = repo
        .commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
        .unwrap()
        .to_string();
    (tmp, root, sha)
}

/// A real repo (one commit, so a worktree can be added) whose `.worktrees/` holds one
/// REGISTERED linked worktree, `registered`, made by git itself rather than faked, so the
/// registration a reader sees is the one `git worktree add` writes. Returns the temp dir, the
/// main checkout and the worktree.
pub(crate) fn repo_with_worktree() -> (TempDir, PathBuf, PathBuf) {
    let (tmp, root, _sha) = git_fixture_with_commit();
    let wt_parent = root.join(".worktrees");
    std::fs::create_dir_all(&wt_parent).unwrap();
    let worktree = wt_parent.join("registered");
    let repo = git2::Repository::open(&root).unwrap();
    repo.worktree("registered", &worktree, None).unwrap();
    (tmp, root, worktree)
}

/// [`repo_with_worktree`] without the worktree's path.
pub(crate) fn repo_with_registered_worktree() -> (TempDir, PathBuf) {
    let (tmp, root, _worktree) = repo_with_worktree();
    (tmp, root)
}
/// The session's project in a plain checkout at `root`: the project is the git root, with no
/// main checkout and no umbrella.
pub(crate) fn plain(root: &std::path::Path) -> crate::librarian::current_project::CurrentProject {
    crate::librarian::current_project::CurrentProject {
        abs_path: root.to_path_buf(),
        git_root: root.to_path_buf(),
        main_root: None,
        umbrella: None,
    }
}

/// A context that reads `project`'s derived index, its old catalog holding `rows`, with the git
/// root as the one catalog root `r` (`doc(create)` names it). `project` must be a temp directory
/// that is its own opted-in repository (`derived::testkit::opted_in`).
pub(crate) fn derived_ctx(
    project: crate::librarian::current_project::CurrentProject,
    rows: &[crate::librarian::catalog::artifact::ArtifactRow],
) -> super::ToolContext {
    let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
    for row in rows {
        crate::librarian::catalog::artifact::upsert(&cat, row).unwrap();
    }
    let ctx = super::TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: project.git_root.clone(),
        })
        .with_current_project(std::sync::Arc::new(project))
        .with_derived_reads()
        .build();
    assert!(
        super::derived_checkout(&ctx).unwrap().is_some(),
        "precondition: the context reads the checkout's derived index"
    );
    ctx
}
/// The id E3's rule gives the file `rel` under `root`.
pub(crate) fn id_at(root: &std::path::Path, rel: &str) -> String {
    crate::librarian::ids::artifact_id_from_abs(&root.join(rel))
}

/// The commit time of `HEAD` in `root`, in milliseconds.
pub(crate) fn head_ms(root: &std::path::Path) -> i64 {
    let seconds: i64 =
        crate::librarian::derived::testkit::git(root, &["log", "-1", "--format=%ct"])
            .trim()
            .parse()
            .unwrap();
    seconds * 1000
}
/// Make the derived index of the checkout at `root` refuse every open, deterministically: its side
/// files removed and the catalog path holding bytes that are not a database, so `open_fresh` refuses
/// with "the derived index of this checkout cannot be opened: ..." (`schema::open` answers
/// `NotADatabase`). Returns the bytes written.
pub(crate) fn break_derived_index(root: &std::path::Path) -> Vec<u8> {
    use crate::librarian::derived::guard::CATALOG_NAMES;
    for name in CATALOG_NAMES {
        match std::fs::remove_file(root.join(name)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("removing {name}: {e}"),
        }
    }
    let path = crate::librarian::derived::schema::derived_catalog_in(root);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let bytes = vec![b'x'; 4096];
    std::fs::write(&path, &bytes).unwrap();
    bytes
}

/// The text every call over a [`break_derived_index`]-ed checkout is refused with.
pub(crate) const BROKEN_INDEX_REFUSAL: &str = "the derived index of this checkout cannot be opened";

#[test]
fn repo_with_worktree_gives_a_worktree_git_has_registered() {
    let (_tmp, main, worktree) = repo_with_worktree();
    let repo = git2::Repository::open(&main).unwrap();
    let names = repo.worktrees().unwrap();
    assert_eq!(
        names.iter().flatten().collect::<Vec<_>>(),
        vec!["registered"]
    );
    assert_eq!(
        repo.find_worktree("registered")
            .unwrap()
            .path()
            .canonicalize()
            .unwrap(),
        worktree.canonicalize().unwrap()
    );
    assert!(
        worktree.join("a.txt").is_file(),
        "the worktree is checked out"
    );
}
