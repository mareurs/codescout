//! The skeleton step: the first bare `codescout box` call of a repository makes the root index
//! (`.codescout/harness.md`) and the root ledger (`runtime`) when they are missing, and says so in
//! lines that follow the view.

use std::io::Write as _;
use std::path::Path;

use super::new::{commit_commands, is_at_root, make_box, on_one_line, quoted_root, ROOT_LEDGER};
use super::open::{git, root_ledger_is_missing, ROOT_INDEX};
use super::BoxArgs;
use crate::util::path_security::{is_linked_worktree, worktree_main_root};

/// The text of a new root index. Short and generic: the long reference is in the card
/// (`codescout box help`).
const INDEX_TEXT: &str = include_str!("skeleton/root-index.md");

/// The message of the commit that the lines propose.
const COMMIT_MESSAGE: &str = "docs: the box skeleton";

/// Whether the call is the root view: no key, no verb and no `--help`. Only that call runs the step.
pub(super) fn is_bare_view(args: &BoxArgs) -> bool {
    args.key.is_none() && args.verb.is_none() && !args.help
}

/// Write the index into `root`. `Ok(true)` when this call made it, `Ok(false)` when a file (or a
/// link, or a folder) is already there, whatever its bytes: an existing index is never touched.
fn make_index(root: &Path) -> std::io::Result<bool> {
    let path = root.join(ROOT_INDEX);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    if let Err(e) = file.write_all(INDEX_TEXT.as_bytes()) {
        // Do not leave half an index that the next call would take for a made one.
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(true)
}

/// One line for each of `paths` (relative to `root`) that git ignores: the path and the line that
/// un-ignores it. The step does not edit `.gitignore`; it is the user's file.
fn ignored_lines(root: &Path, paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter(|p| git(root, &["check-ignore", "-q", "--", p]).is_some())
        .map(|p| {
            format!(
                "skeleton: .gitignore ignores {}; add the line !/{p}",
                quoted_root(Path::new(p))
            )
        })
        .collect()
}

/// Make what the root box lacks and return the lines for the answer. Empty when the call is not the
/// root view, when nothing is missing, or when the repository cannot be resolved (the view says why).
/// In a linked worktree it makes nothing: one line names the main checkout.
#[allow(dead_code)] // The root view calls it.
pub(super) async fn ensure(args: &BoxArgs, cwd: &Path) -> Vec<String> {
    if !is_bare_view(args) {
        return Vec::new();
    }
    let Ok(root) = super::project_root(args, cwd) else {
        return Vec::new();
    };
    let index_missing = !root.join(ROOT_INDEX).exists();
    let ledger_missing = root_ledger_is_missing(&root);
    if !index_missing && !ledger_missing {
        return Vec::new();
    }
    if is_linked_worktree(&root) {
        let main = worktree_main_root(&root).map_or_else(
            || "the main checkout".to_string(),
            |m| m.display().to_string(),
        );
        return vec![format!(
            "skeleton: this is a linked worktree of {main}; run codescout box there to make the missing parts"
        )];
    }
    let mut lines = Vec::new();
    let mut made: Vec<String> = Vec::new();
    if index_missing {
        match make_index(&root) {
            Ok(true) => made.push(ROOT_INDEX.to_string()),
            Ok(false) => {}
            Err(e) => lines.push(format!(
                "skeleton: the index {ROOT_INDEX} was not made: {}",
                on_one_line(&e.to_string())
            )),
        }
    }
    if ledger_missing {
        let ledger = BoxArgs {
            key: Some("new".to_string()),
            verb: Some(ROOT_LEDGER.to_string()),
            args: vec!["--title".to_string(), "Runtime".to_string()],
            project: args.project.clone(),
            json: false,
            help: false,
            root_form: false,
        };
        match make_box(&ledger, cwd).await {
            Ok(m) => {
                made.push(m.rel_path);
                made.extend(m.written);
                made.extend(m.also_commit);
            }
            // Two calls at once: the other one made it, and the view shows it.
            Err(_) if !root_ledger_is_missing(&root) => {}
            Err(refusal) => lines.push(format!(
                "skeleton: the root ledger was not made: {}",
                on_one_line(&refusal.reason)
            )),
        }
    }
    if !made.is_empty() {
        let paths: Vec<&str> = made.iter().map(String::as_str).collect();
        let (add, commit) = commit_commands(&root, is_at_root(&root, cwd), &paths, COMMIT_MESSAGE);
        lines.insert(0, format!("skeleton: made {}", made.join(", ")));
        lines.insert(1, format!("skeleton: {add}"));
        lines.insert(2, format!("skeleton: {commit}"));
        lines.extend(ignored_lines(&root, &made));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::super::commit::tests::{repo_with_readme, T};
    use super::*;

    fn args(key: Option<&str>, verb: Option<&str>, help: bool) -> BoxArgs {
        BoxArgs {
            key: key.map(String::from),
            verb: verb.map(String::from),
            args: Vec::new(),
            project: None,
            json: false,
            help,
            root_form: false,
        }
    }

    /// An empty git repository: `.git` and nothing else.
    fn empty_repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let out = std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(d.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(out.status.success());
        d
    }

    #[test]
    fn only_the_root_view_is_a_bare_view() {
        assert!(is_bare_view(&args(None, None, false)));
        assert!(!is_bare_view(&args(Some("frictions"), None, false)));
        assert!(!is_bare_view(&args(None, Some("add"), false)));
        assert!(!is_bare_view(&args(None, None, true)));
        assert!(!is_bare_view(&args(Some("new"), None, false)));
        assert!(!is_bare_view(&args(Some("new"), Some("runtime"), false)));
    }

    #[test]
    fn the_index_text_is_short_and_teaches_the_two_entry_points() {
        assert!(INDEX_TEXT.len() <= 2200, "{} bytes", INDEX_TEXT.len());
        assert!(INDEX_TEXT.contains("codescout box help"));
        assert!(INDEX_TEXT.contains("codescout box new"));
        assert!(!INDEX_TEXT.contains("src/"));
        assert!(!INDEX_TEXT.contains("tests/test_"));
    }

    /// The root view prints the first paragraph clipped at 600 bytes: the teaching must fit whole.
    #[test]
    fn the_first_paragraph_of_the_index_text_fits_the_root_view_whole() {
        let first = INDEX_TEXT.split("\n\n").nth(1).unwrap();
        assert!(first.len() <= 600, "{} bytes: {first}", first.len());
        assert!(first.contains("`codescout box`"));
        assert!(first.contains("runtime"));
    }

    #[test]
    fn make_index_writes_the_text_into_an_empty_repository() {
        let d = empty_repo();
        assert!(make_index(d.path()).unwrap());
        let text = std::fs::read_to_string(d.path().join(ROOT_INDEX)).unwrap();
        assert_eq!(text, INDEX_TEXT);
    }

    #[test]
    fn make_index_leaves_an_existing_file_of_any_bytes_alone() {
        for bytes in [&b"my own index\n"[..], &b""[..], &[0xff, 0xfe, 0x00][..]] {
            let d = empty_repo();
            let path = d.path().join(ROOT_INDEX);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            assert!(!make_index(d.path()).unwrap(), "{bytes:?}");
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn ignored_lines_name_what_git_ignores_and_nothing_else() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(".gitignore", "/.codescout/*\n");
        let root = t.repo.path();
        let lines = ignored_lines(
            root,
            &[
                ".codescout/harness.md".to_string(),
                "docs/trackers/ledgers/runtime/readme.md".to_string(),
            ],
        );
        assert_eq!(
            lines,
            [
                "skeleton: .gitignore ignores .codescout/harness.md; add the line !/.codescout/harness.md"
            ]
        );
        assert!(ignored_lines(root, &["docs/a.md".to_string()]).is_empty());
    }

    /// A repository whose root ledger exists, so that the step makes the index only: the make of a
    /// ledger goes through the `doc` door and the shared catalog, which a unit test must not reach.
    fn repo_with_a_ledger() -> T {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(
            "docs/trackers/ledgers/runtime/readme.md",
            "---\ntitle: Runtime\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nThe root ledger.\n",
        );
        t
    }

    #[tokio::test]
    async fn ensure_makes_the_index_says_so_and_a_second_call_is_silent() {
        let t = repo_with_a_ledger();
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&args(None, None, false), &cwd).await;
        assert_eq!(
            lines,
            [
                "skeleton: made .codescout/harness.md",
                "skeleton: git add .codescout/harness.md",
                "skeleton: git commit -m \"docs: the box skeleton\" -- .codescout/harness.md",
            ]
        );
        assert_eq!(
            std::fs::read_to_string(cwd.join(ROOT_INDEX)).unwrap(),
            INDEX_TEXT
        );
        assert!(ensure(&args(None, None, false), &cwd).await.is_empty());
    }

    #[tokio::test]
    async fn ensure_from_a_subfolder_prints_git_dash_c() {
        let t = repo_with_a_ledger();
        let root = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&args(None, None, false), &root.join("docs")).await;
        let git = format!("git -C {}", quoted_root(&root));
        assert_eq!(
            lines[1],
            format!("skeleton: {git} add .codescout/harness.md")
        );
        assert_eq!(
            lines[2],
            format!(
                "skeleton: {git} commit -m \"docs: the box skeleton\" -- .codescout/harness.md"
            )
        );
    }

    #[tokio::test]
    async fn ensure_leaves_an_existing_index_alone_and_says_nothing() {
        let t = repo_with_a_ledger();
        t.write(ROOT_INDEX, "mine\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        assert!(ensure(&args(None, None, false), &cwd).await.is_empty());
        assert_eq!(
            std::fs::read_to_string(cwd.join(ROOT_INDEX)).unwrap(),
            "mine\n"
        );
    }

    /// A refusal of the make says so on one line. The folder of the ledger holds a file, which the
    /// make refuses before the door.
    #[tokio::test]
    async fn ensure_says_in_one_line_why_the_ledger_was_not_made() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(ROOT_INDEX, "mine\n");
        t.write("docs/trackers/ledgers/runtime/stray.txt", "x\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&args(None, None, false), &cwd).await;
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].starts_with("skeleton: the root ledger was not made: "),
            "{lines:?}"
        );
        assert!(!lines[0].contains('\n'));
        assert!(
            lines[0].contains("docs/trackers/ledgers/runtime"),
            "{lines:?}"
        );
        assert!(root_ledger_is_missing(&cwd));
    }

    #[tokio::test]
    async fn ensure_makes_nothing_for_any_call_but_the_bare_view() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        for a in [
            args(Some("help"), None, false),
            args(Some("new"), None, false),
            args(None, Some("add"), false),
            args(None, Some("check"), false),
            args(None, None, true),
        ] {
            assert!(ensure(&a, &cwd).await.is_empty(), "{a:?}");
        }
        assert!(!cwd.join(ROOT_INDEX).exists());
        assert!(root_ledger_is_missing(&cwd));
    }

    #[tokio::test]
    async fn ensure_in_a_linked_worktree_makes_nothing_and_names_the_main_checkout() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let wt = t.repo.path().join("wt");
        t.g(&["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "side"]);
        let cwd = std::fs::canonicalize(&wt).unwrap();
        let lines = ensure(&args(None, None, false), &cwd).await;
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].starts_with("skeleton: this is a linked worktree of "),
            "{lines:?}"
        );
        assert!(lines[0].contains("run codescout box there"), "{lines:?}");
        assert!(!cwd.join(ROOT_INDEX).exists());
        assert!(root_ledger_is_missing(&cwd));
    }

    #[tokio::test]
    async fn ensure_names_an_ignored_made_path() {
        let t = repo_with_a_ledger();
        t.write(".gitignore", "/.codescout/*\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&args(None, None, false), &cwd).await;
        assert!(
            lines.contains(&"skeleton: .gitignore ignores .codescout/harness.md; add the line !/.codescout/harness.md".to_string()),
            "{lines:?}"
        );
        assert_eq!(
            std::fs::read_to_string(cwd.join(".gitignore")).unwrap(),
            "/.codescout/*\n"
        );
    }
}
