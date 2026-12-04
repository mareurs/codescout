//! The context the audit tests share: `audit_doc_refs` reads a checkout's derived index, so each
//! test works in a temp directory that is its own git repository and has opted in (the root
//! `.gitignore` committed with the catalog's ignore line). The index lays the working tree over
//! `HEAD`, so the files a test writes need no commit.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use codescout::librarian::{
    catalog::Catalog,
    current_project::CurrentProject,
    tools::ToolContext,
    workspace::{Root, WorkspaceConfig},
};

const IGNORE_LINE: &str = "/.codescout/derived.db*";

fn git(root: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(root)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?} failed in {root:?}");
}

/// Make `root` a git repository that has opted in: its `.gitignore` carries the catalog's ignore
/// line and is committed alone.
pub fn opt_in(root: &Path) {
    git(root, &["init", "--quiet"]);
    git(root, &["config", "core.autocrlf", "false"]);
    git(root, &["config", "core.excludesFile", "/dev/null"]);
    let ignore = root.join(".gitignore");
    let mut text = std::fs::read_to_string(&ignore).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(IGNORE_LINE);
    text.push('\n');
    std::fs::write(&ignore, text).unwrap();
    git(root, &["add", "--", ".gitignore"]);
    git(root, &["commit", "--quiet", "-m", "opt in"]);
}

/// Copy the directory tree `from` into `to`.
pub fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A temp repository holding a copy of the fixture `from`, opted in. The root is canonical.
pub fn fixture_checkout(from: &Path) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    copy_tree(from, &root);
    opt_in(&root);
    (tmp, root)
}

/// An empty temp repository, opted in. The root is canonical.
pub fn empty_checkout() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    opt_in(&root);
    (tmp, root)
}

/// A context reading `root`'s derived index, with an in-memory catalog and no LSP. `root` must be
/// a repository that has opted in.
pub fn checkout_ctx(root: PathBuf, name: &str) -> ToolContext {
    ToolContext {
        lsp: codescout::lsp::MockLspProvider::with_client(codescout::lsp::MockLspClient::default()),
        catalog: Arc::new(parking_lot::Mutex::new(Catalog::open_in_memory().unwrap())),
        // A path in a temporary directory removed at once: no old catalog lies there.
        old_catalog_path: tempfile::tempdir().unwrap().path().join("catalog.db"),
        workspace: Arc::new(WorkspaceConfig {
            roots: vec![Root {
                name: name.into(),
                path: root.clone(),
            }],
            ignore: vec![],
            rules: vec![],
            umbrellas: vec![],
        }),
        rules: Arc::new(vec![]),
        progress: None,
        tool_timeout_secs: codescout::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
        write_lock_timeout_secs: codescout::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        embedding: None,
        derived_vectors: None,
        current_project: Some(Arc::new(CurrentProject {
            abs_path: root.clone(),
            git_root: root,
            main_root: None,
            umbrella: None,
        })),
    }
}
